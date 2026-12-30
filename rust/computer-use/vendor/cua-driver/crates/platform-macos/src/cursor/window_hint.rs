// SPDX-License-Identifier: MIT

//! DSH's glowing border around the window the agent works in, and the small
//! hint at its lower edge. Both are blue while the agent works and grey while every
//! chat that uses the window waits for the person.
//!
//! They are layers of the pointer's overlay windows, so they take no clicks,
//! sit where the pointer sits in the window order, stay out of the agent's
//! pictures and end with the process. Core Animation plays the fades; a border
//! that rests draws no frame.

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use serde_json::Value;

/// How long the border stays after the last action.
const BORDER_FOR: Duration = Duration::from_secs(60);
/// How long the hint stays while the agent works.
const HINT_FOR: Duration = Duration::from_secs(10);
/// How long the border takes to leave.
const LEAVE: Duration = Duration::from_secs(1);
/// How often the window under a shown border is looked at.
pub(crate) const FOLLOW_EVERY: Duration = Duration::from_millis(100);

// ── Which window, in which state ──────────────────────────────────────────

/// What a chat told about itself. Messages can pass each other on the way, so
/// each kind is compared with the newest of its kind.
#[derive(Debug, Default)]
struct Chat {
    window: Option<u32>,
    waiting: bool,
    /// Time since the last action; it stands still while the chat waits.
    idle: Duration,
    /// Numbers of the newest action, wait and end.
    acted: u64,
    waited: u64,
    ended: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Change {
    Work(u32),
    Wait(bool),
    End,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Wanted {
    window: u32,
    paused: bool,
    hint: bool,
}

#[derive(Debug, Default)]
struct Hints {
    chats: HashMap<String, Chat>,
    language: String,
    clock: Option<Instant>,
    /// The window and state the hint came up for, and when.
    came: Option<(u32, bool, Instant)>,
}

impl Hints {
    fn advance(&mut self, now: Instant) {
        let passed = self
            .clock
            .map_or(Duration::ZERO, |then| now.saturating_duration_since(then));
        self.clock = Some(now);
        self.chats.retain(|_, chat| {
            if !chat.waiting {
                chat.idle = chat.idle.saturating_add(passed);
            }
            chat.waiting || chat.idle < BORDER_FOR
        });
    }

    fn apply(&mut self, chat: &str, number: u64, change: Change, now: Instant) {
        self.advance(now);
        let chat = self.chats.entry(chat.to_owned()).or_default();
        if number < chat.ended {
            return;
        }
        match change {
            Change::Work(window) if number >= chat.acted => {
                (chat.window, chat.acted, chat.idle) = (Some(window), number, Duration::ZERO);
            }
            Change::Wait(waiting) if number >= chat.waited => {
                (chat.waiting, chat.waited) = (waiting, number);
            }
            // Kept for a while, so that a late message of the turn that ended
            // cannot bring its border back.
            Change::End => {
                (chat.window, chat.waiting, chat.ended) = (None, false, number);
                chat.idle = Duration::ZERO;
            }
            Change::Work(_) | Change::Wait(_) => {}
        }
    }

    /// The border to show now: of the window worked in last among those that
    /// `visible` accepts.
    fn wanted(&mut self, now: Instant, visible: impl Fn(u32) -> bool) -> Option<Wanted> {
        self.advance(now);
        let mut latest: Vec<(u64, u32)> = self
            .chats
            .values()
            .filter_map(|chat| chat.window.map(|window| (chat.acted, window)))
            .collect();
        latest.sort_unstable_by(|a, b| b.cmp(a));
        let Some(window) = latest
            .into_iter()
            .map(|(_, window)| window)
            .find(|window| visible(*window))
        else {
            self.came = None;
            return None;
        };
        let paused = self
            .chats
            .values()
            .filter(|chat| chat.window == Some(window))
            .all(|chat| chat.waiting);
        let since = match self.came {
            Some((before, was, since)) if (before, was) == (window, paused) => since,
            _ => now,
        };
        self.came = Some((window, paused, since));
        let hint = paused || now.saturating_duration_since(since) < HINT_FOR;
        Some(Wanted { window, paused, hint })
    }
}

static HINTS: LazyLock<Mutex<Hints>> = LazyLock::new(Mutex::default);
static NEWS: AtomicBool = AtomicBool::new(false);

/// A message from DSH: `{action: work|wait|end, chat, number, window_id,
/// waiting, language}`.
pub fn request(request: &Value) {
    let (Some(chat), Some(number)) = (request["chat"].as_str(), request["number"].as_u64()) else {
        return;
    };
    let change = match request["action"].as_str() {
        Some("work") => {
            let window = request["window_id"].as_u64().and_then(|id| u32::try_from(id).ok());
            let Some(window) = window.filter(|id| *id != 0) else {
                return;
            };
            Change::Work(window)
        }
        Some("wait") => Change::Wait(request["waiting"] == true),
        Some("end") => Change::End,
        _ => return,
    };
    {
        let mut hints = HINTS.lock().unwrap();
        if let Some(language) = request["language"].as_str() {
            hints.language = language.to_owned();
        }
        hints.apply(chat, number, change, Instant::now());
    }
    NEWS.store(true, Ordering::Release);
    super::overlay::wake();
}

/// The hint's words in full and short.
fn words(language: &str, paused: bool) -> (&'static str, &'static str) {
    let [operating, operating_short, waiting, waiting_short] = match language {
        "zh" => [
            "DeepSeek Harness 正在操作",
            "操作中",
            "DeepSeek Harness 已暂停",
            "已暂停",
        ],
        "ja" => [
            "DeepSeek Harness が操作中です",
            "操作中",
            "DeepSeek Harness は一時停止中です",
            "一時停止中",
        ],
        "es" => [
            "DeepSeek Harness está operando",
            "Operando",
            "DeepSeek Harness está en pausa",
            "En pausa",
        ],
        "fr" => [
            "DeepSeek Harness opère",
            "Opère",
            "DeepSeek Harness est en pause",
            "En pause",
        ],
        "de" => [
            "DeepSeek Harness steuert",
            "Steuert",
            "DeepSeek Harness ist pausiert",
            "Pausiert",
        ],
        "ru" => [
            "DeepSeek Harness управляет",
            "Управляет",
            "DeepSeek Harness приостановлен",
            "На паузе",
        ],
        "pt" => [
            "DeepSeek Harness está operando",
            "Operando",
            "DeepSeek Harness está pausado",
            "Pausado",
        ],
        _ => [
            "DeepSeek Harness is operating",
            "Operating",
            "DeepSeek Harness is paused",
            "Paused",
        ],
    };
    if paused {
        (waiting, waiting_short)
    } else {
        (operating, operating_short)
    }
}

/// What the hint says in a window this wide; nothing in a narrow one.
fn words_for(width: f64, language: &str, paused: bool) -> Option<&'static str> {
    let (full, short) = words(language, paused);
    if width >= 360.0 {
        Some(full)
    } else if width >= 180.0 {
        Some(short)
    } else {
        None
    }
}

// ── Following the window ──────────────────────────────────────────────────

/// Everything the layers show.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct View {
    window: u32,
    paused: bool,
    hint: bool,
    language: String,
    /// `[left, top, width, height]` in global points.
    bounds: [f64; 4],
}

/// What changed for the render loop.
#[derive(Debug, Default)]
pub(crate) struct Step {
    /// New layers to draw: `Some(None)` takes them away.
    pub(crate) change: Option<Option<View>>,
    /// The border leaves with a fade rather than at once.
    pub(crate) fade: bool,
    /// Another window of the target's place in the order came above the
    /// overlay.
    pub(crate) behind: bool,
}

#[derive(Debug, Default)]
pub(crate) struct Follow {
    shown: Option<View>,
    /// The window of a border that is fading out, and when it is gone.
    leaving: Option<(u32, Instant)>,
    looked: Option<Instant>,
}

/// The bounds of `window` while it is on screen on the current Space.
fn visible_bounds(window: u32) -> Option<[f64; 4]> {
    let info = crate::windows::describe_window(window)?;
    let here = crate::windows::window_on_current_space_by_id(window) != Some(false);
    let size = &info.bounds;
    (info.is_on_screen && here && size.width >= 80.0 && size.height >= 60.0).then_some([
        size.x,
        size.y,
        size.width,
        size.height,
    ])
}

impl Follow {
    /// Whether the loop must keep waking to look at the window.
    pub(crate) fn following(&self) -> bool {
        self.leaving.is_some() || !HINTS.lock().unwrap().chats.is_empty()
    }

    /// The window the overlay must sit above for the border, while it shows.
    pub(crate) fn window(&self) -> Option<u64> {
        self.shown
            .as_ref()
            .map(|view| view.window)
            .or(self.leaving.map(|(window, _)| window))
            .map(u64::from)
    }

    /// Forget what was drawn: the overlay windows are new.
    pub(crate) fn redraw(&mut self) {
        (self.shown, self.leaving, self.looked) = (None, None, None);
    }

    pub(crate) fn step(&mut self, now: Instant) -> Step {
        let news = NEWS.swap(false, Ordering::AcqRel);
        let early = self
            .looked
            .is_some_and(|at| now.saturating_duration_since(at) < FOLLOW_EVERY);
        if early && !news {
            return Step::default();
        }
        self.looked = Some(now);
        if self.leaving.is_some_and(|(_, until)| now >= until) {
            self.leaving = None;
        }
        let found = std::cell::RefCell::new(HashMap::new());
        let bounds = |window: u32| {
            *found
                .borrow_mut()
                .entry(window)
                .or_insert_with(|| visible_bounds(window))
        };
        let view = {
            let mut hints = HINTS.lock().unwrap();
            if hints.chats.is_empty() {
                None
            } else {
                let wanted = hints.wanted(now, |window| bounds(window).is_some());
                wanted.and_then(|wanted| {
                    Some(View {
                        window: wanted.window,
                        paused: wanted.paused,
                        hint: wanted.hint,
                        language: hints.language.clone(),
                        bounds: bounds(wanted.window)?,
                    })
                })
            }
        };
        let mut step = Step::default();
        if view != self.shown {
            match (&self.shown, &view) {
                // Ended or ran out: it fades. A window that closed, was
                // minimized or left the Space takes its border at once.
                (Some(before), None) if bounds(before.window).is_some() => {
                    self.leaving = Some((before.window, now + LEAVE));
                    step.fade = true;
                }
                _ => self.leaving = None,
            }
            self.shown = view.clone();
            step.change = Some(view);
        }
        step.behind = self.shown.as_ref().is_some_and(|view| overlay_below(view.window));
        step
    }

    /// Whether the overlay windows must be on screen for the border.
    pub(crate) fn on_screen(&self) -> bool {
        self.shown.is_some() || self.leaving.is_some()
    }
}

fn overlay_below(target: u32) -> bool {
    let windows = crate::windows::visible_windows_without_spaces();
    let Some(front) = windows.iter().find(|window| window.window_id == target) else {
        return false;
    };
    windows
        .iter()
        .any(|window| super::overlay::is_overlay_window(window.window_id) && window.z_index < front.z_index)
}

// ── Layers ────────────────────────────────────────────────────────────────

/// DSH's blue, and the grey it turns into while the agent waits.
const BLUE: [f64; 3] = [77.0, 107.0, 254.0];
const GREY: [f64; 3] = [110.0, 116.0, 128.0];
/// The solid line.
const BORDER: f64 = 2.0;
const RADIUS: f64 = 10.0;
/// The soft light around the line, inwards and outwards: a close, bright one
/// and a wide one.
const GLOWS: [Glow; 2] =
    [Glow { width: 5.0, opacity: 0.95, blur: 5.0 }, Glow { width: 12.0, opacity: 0.85, blur: 16.0 }];

/// The blurred shadow of a ring `width` wide along the line. Only the shadow
/// is drawn, so the light has no edge of its own.
struct Glow {
    width: f64,
    opacity: f32,
    blur: f64,
}
const HINT_HEIGHT: f64 = 26.0;
const HINT_BOTTOM: f64 = 14.0;
const LEFT: f64 = 11.0;
const ICON: f64 = 11.0;
const GAP: f64 = 6.0;
const RIGHT: f64 = 13.0;
/// The hint comes this long after the border, and takes this long to rise.
const HINT_DELAY: f64 = 0.37;
const HINT_RISE: f64 = 0.44;

/// The layers of one overlay window.
#[derive(Clone, Copy)]
pub(crate) struct Layers {
    frame: usize,
    glows: [usize; 2],
    hint: usize,
    icon: usize,
    text: usize,
}

#[repr(C)]
struct CGColor {
    _private: [u8; 0],
}

// SAFETY: the encoding of a `CGColorRef` is a pointer to this struct.
unsafe impl objc2::RefEncode for CGColor {
    const ENCODING_REF: objc2::Encoding = objc2::Encoding::Pointer(&objc2::Encoding::Struct("CGColor", &[]));
}

#[repr(C)]
struct CGPath {
    _private: [u8; 0],
}

// SAFETY: the encoding of a `CGPathRef` is a pointer to this struct.
unsafe impl objc2::RefEncode for CGPath {
    const ENCODING_REF: objc2::Encoding = objc2::Encoding::Pointer(&objc2::Encoding::Struct("CGPath", &[]));
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGPathCreateWithRoundedRect(
        rect: objc2_foundation::NSRect,
        corner_width: f64,
        corner_height: f64,
        transform: *const c_void,
    ) -> *mut CGPath;
    fn CGPathCreateCopyByStrokingPath(
        path: *const CGPath,
        transform: *const c_void,
        width: f64,
        cap: i32,
        join: i32,
        miter_limit: f64,
    ) -> *mut CGPath;
    fn CGPathRelease(path: *mut CGPath);
    fn CGColorCreateSRGB(red: f64, green: f64, blue: f64, alpha: f64) -> *mut CGColor;
    fn CGColorRelease(color: *mut CGColor);
    fn CGImageRelease(image: *mut c_void);
}

#[link(name = "QuartzCore", kind = "framework")]
extern "C" {
    fn CACurrentMediaTime() -> f64;
}

type Id = *mut objc2::runtime::AnyObject;

unsafe fn new_layer(parent: Id, class: &objc2::runtime::AnyClass) -> Id {
    use objc2::msg_send;
    let layer: Id = msg_send![class, new];
    let _: () = msg_send![parent, addSublayer: layer];
    let _: () = msg_send![layer, release]; // owned by the parent
    layer
}

/// A ring `width` wide along the line around a window of `size`. The caller
/// releases it.
unsafe fn ring(size: objc2_foundation::NSSize, radius: f64, width: f64) -> *mut CGPath {
    use objc2_foundation::{NSPoint, NSRect, NSSize};
    let line = NSSize::new((size.width - BORDER).max(0.0), (size.height - BORDER).max(0.0));
    // CoreGraphics stops the process at a corner larger than half a side.
    let radius = (radius - BORDER / 2.0).clamp(0.0, line.width.min(line.height) / 2.0);
    let rect = NSRect::new(NSPoint::new(BORDER / 2.0, BORDER / 2.0), line);
    let along = CGPathCreateWithRoundedRect(rect, radius, radius, std::ptr::null());
    // A butt cap and a round join, as `kCGLineCapButt` and `kCGLineJoinRound`.
    let ring = CGPathCreateCopyByStrokingPath(along, std::ptr::null(), width, 0, 1, 10.0);
    CGPathRelease(along);
    ring
}

/// Make the hidden layers of one overlay window, below the pointer's layer.
///
/// # Safety
/// `root` is a live `CALayer`, and this runs on the main queue.
pub(crate) unsafe fn create_layers(root: *mut objc2::runtime::AnyObject) -> Layers {
    use objc2::{class, msg_send};
    let frame = new_layer(root, class!(CALayer));
    let _: () = msg_send![frame, setOpacity: 0.0_f32];
    let _: () = msg_send![frame, setBorderWidth: BORDER];
    // Below the hint.
    let glows = GLOWS.map(|glow| {
        let layer = new_layer(frame, class!(CALayer));
        let _: () = msg_send![layer, setShadowOpacity: glow.opacity];
        let _: () = msg_send![layer, setShadowRadius: glow.blur];
        let _: () = msg_send![layer, setShadowOffset: objc2_foundation::NSSize::new(0.0, 0.0)];
        layer as usize
    });
    let hint = new_layer(frame, class!(CALayer));
    let _: () = msg_send![hint, setCornerRadius: HINT_HEIGHT / 2.0];
    let _: () = msg_send![hint, setShadowOpacity: 0.25_f32];
    let _: () = msg_send![hint, setShadowRadius: 6.0_f64];
    let _: () = msg_send![hint, setShadowOffset: objc2_foundation::NSSize::new(0.0, -3.0)];
    let _: () = msg_send![hint, setOpacity: 0.0_f32];
    let icon = new_layer(hint, class!(CALayer));
    let text = new_layer(hint, class!(CATextLayer));
    let font: Id = msg_send![class!(NSFont), systemFontOfSize: 12.0_f64, weight: 0.23_f64];
    let _: () = msg_send![text, setFont: font as *const c_void];
    let _: () = msg_send![text, setFontSize: 12.0_f64];
    let white = CGColorCreateSRGB(1.0, 1.0, 1.0, 1.0);
    let _: () = msg_send![text, setForegroundColor: white];
    CGColorRelease(white);
    let _: () = msg_send![text, setTruncationMode: &*objc2_foundation::NSString::from_str("end")];
    Layers {
        frame: frame as usize,
        glows,
        hint: hint as usize,
        icon: icon as usize,
        text: text as usize,
    }
}

/// The agent's pointer, or a pause sign while it waits, in white.
fn icon(paused: bool, scale: f32) -> Option<tiny_skia::Pixmap> {
    use tiny_skia::{FillRule, Paint, PathBuilder, Rect, Transform};
    let side = (ICON as f32 * scale).ceil() as u32;
    let mut pixmap = tiny_skia::Pixmap::new(side, side)?;
    let mut path = PathBuilder::new();
    if paused {
        for left in [2.0, 6.7] {
            path.push_rect(Rect::from_xywh(left, 1.5, 2.3, 8.0)?);
        }
    } else {
        path.move_to(0.6, 1.6);
        path.quad_to(0.0, 0.0, 1.6, 0.6);
        path.line_to(10.0, 3.9);
        path.quad_to(11.6, 4.6, 10.0, 5.4);
        path.line_to(7.0, 7.0);
        path.line_to(5.4, 10.0);
        path.quad_to(4.6, 11.6, 3.9, 10.0);
        path.close();
    }
    let mut paint = Paint::default();
    paint.set_color_rgba8(255, 255, 255, 255);
    paint.anti_alias = true;
    pixmap.fill_path(
        &path.finish()?,
        &paint,
        FillRule::Winding,
        Transform::from_scale(scale, scale),
        None,
    );
    Some(pixmap)
}

/// Draw `view` into one overlay window whose display is at `display` in global
/// points. `None` takes the border away, with a fade when `fade`.
///
/// # Safety
/// `layers` belong to a live window, and this runs on the main queue.
unsafe fn draw(layers: Layers, display: (f64, f64), scale: f64, view: Option<&View>, fade: bool) {
    use objc2::{class, msg_send};
    use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

    let (frame, hint, symbol, text) = (
        layers.frame as Id,
        layers.hint as Id,
        layers.icon as Id,
        layers.text as Id,
    );
    let workspace: Id = msg_send![class!(NSWorkspace), sharedWorkspace];
    let still: bool = msg_send![workspace, accessibilityDisplayShouldReduceMotion];
    let transaction = class!(CATransaction);

    let Some(view) = view else {
        let _: () = msg_send![transaction, begin];
        let _: () = msg_send![transaction, setDisableActions: !fade || still];
        let _: () = msg_send![transaction, setAnimationDuration: LEAVE.as_secs_f64()];
        let _: () = msg_send![frame, setOpacity: 0.0_f32];
        let _: () = msg_send![transaction, commit];
        return;
    };

    // Place everything without motion.
    let _: () = msg_send![transaction, begin];
    let _: () = msg_send![transaction, setDisableActions: true];
    let root: Id = msg_send![frame, superlayer];
    let flipped: bool = msg_send![root, isGeometryFlipped];
    let area: NSRect = msg_send![root, bounds];
    let [left, top, width, height] = view.bounds;
    let (x, top) = (left - display.0, top - display.1);
    let y = if flipped { top } else { area.size.height - top - height };
    let size = NSSize::new(width, height);
    let _: () = msg_send![frame, setFrame: NSRect::new(NSPoint::new(x, y), size)];
    let fills_display = width >= area.size.width && height >= area.size.height;
    let radius = if fills_display { 0.0 } else { RADIUS };
    let _: () = msg_send![frame, setCornerRadius: radius];
    for (layer, glow) in layers.glows.into_iter().zip(&GLOWS) {
        let layer = layer as Id;
        let _: () = msg_send![layer, setFrame: NSRect::new(NSPoint::new(0.0, 0.0), size)];
        let path = ring(size, radius, glow.width);
        let _: () = msg_send![layer, setShadowPath: path];
        CGPathRelease(path);
    }

    let words = words_for(width, &view.language, view.paused);
    let _: () = msg_send![hint, setHidden: words.is_none()];
    if let Some(words) = words {
        let _: () = msg_send![text, setContentsScale: scale];
        let _: () = msg_send![text, setString: &*NSString::from_str(words)];
        let wanted: NSSize = msg_send![text, preferredFrameSize];
        let room = (width - 24.0 - LEFT - ICON - GAP - RIGHT).max(0.0);
        let text_width = wanted.width.ceil().min(room);
        let pill = LEFT + ICON + GAP + text_width + RIGHT;
        let _: () = msg_send![hint, setFrame: NSRect::new(
            NSPoint::new(((width - pill) / 2.0).round(), HINT_BOTTOM),
            NSSize::new(pill, HINT_HEIGHT),
        )];
        let _: () = msg_send![symbol, setContentsScale: scale];
        let _: () = msg_send![symbol, setFrame: NSRect::new(
            NSPoint::new(LEFT, (HINT_HEIGHT - ICON) / 2.0),
            NSSize::new(ICON, ICON),
        )];
        let _: () = msg_send![text, setFrame: NSRect::new(
            NSPoint::new(LEFT + ICON + GAP, ((HINT_HEIGHT - wanted.height) / 2.0).round()),
            NSSize::new(text_width, wanted.height),
        )];
        let image = icon(view.paused, scale as f32).and_then(|pixmap| super::overlay::pixmap_to_cgimage(&pixmap));
        if let Some(image) = image {
            let _: () = msg_send![symbol, setContents: image as Id];
            CGImageRelease(image as *mut c_void);
        }
    }
    let _: () = msg_send![transaction, commit];

    let shown: f32 = msg_send![frame, opacity];
    let hinted: f32 = msg_send![hint, opacity];
    let comes = shown == 0.0;
    // The colour turns in a quarter of a second, the border comes in two.
    // New layers take their colour at once.
    let _: () = msg_send![transaction, begin];
    let _: () = msg_send![transaction, setDisableActions: comes || still];
    let _: () = msg_send![transaction, setAnimationDuration: 0.25_f64];
    let [red, green, blue] = if view.paused { GREY } else { BLUE };
    let colour = CGColorCreateSRGB(red / 255.0, green / 255.0, blue / 255.0, 1.0);
    let _: () = msg_send![frame, setBorderColor: colour];
    let _: () = msg_send![hint, setBackgroundColor: colour];
    for layer in layers.glows {
        let _: () = msg_send![layer as Id, setShadowColor: colour];
    }
    CGColorRelease(colour);
    let _: () = msg_send![transaction, commit];
    let _: () = msg_send![transaction, begin];
    let _: () = msg_send![transaction, setDisableActions: still];
    let _: () = msg_send![transaction, setAnimationDuration: if comes { 2.0 } else { 0.25 }];
    let _: () = msg_send![frame, setOpacity: 1.0_f32];
    let _: () = msg_send![hint, setOpacity: if view.hint { 1.0_f32 } else { 0.0_f32 }];
    let _: () = msg_send![transaction, commit];

    if view.hint && (comes || hinted == 0.0) && !still {
        let delay = if comes { HINT_DELAY } else { 0.0 };
        rise(hint, "opacity", 0.0, 1.0, delay);
        rise(hint, "transform.translation.y", -6.0, 0.0, delay);
    }
}

unsafe fn rise(layer: Id, path: &str, from: f64, to: f64, delay: f64) {
    use objc2::{class, msg_send};
    use objc2_foundation::NSString;
    let path = NSString::from_str(path);
    let animation: Id = msg_send![class!(CABasicAnimation), animationWithKeyPath: &*path];
    let from: Id = msg_send![class!(NSNumber), numberWithDouble: from];
    let to: Id = msg_send![class!(NSNumber), numberWithDouble: to];
    let _: () = msg_send![animation, setFromValue: from];
    let _: () = msg_send![animation, setToValue: to];
    let _: () = msg_send![animation, setDuration: HINT_RISE];
    let _: () = msg_send![animation, setBeginTime: CACurrentMediaTime() + delay];
    let _: () = msg_send![animation, setFillMode: &*NSString::from_str("backwards")];
    let _: () = msg_send![layer, addAnimation: animation, forKey: &*path];
}

/// One overlay window's layers and where its display is.
pub(crate) type Target = (Layers, (f64, f64), f64);

/// Draw on the main queue, after what is already queued there.
pub(crate) fn dispatch(targets: Vec<Target>, view: Option<View>, fade: bool) {
    #[link(name = "System", kind = "framework")]
    extern "C" {
        static _dispatch_main_q: u8;
        fn dispatch_async_f(queue: *const c_void, context: *mut c_void, work: unsafe extern "C" fn(*mut c_void));
    }
    type Payload = (Vec<Target>, Option<View>, bool);
    unsafe extern "C" fn draw_all(context: *mut c_void) {
        let (targets, view, fade) = *Box::from_raw(context as *mut Payload);
        objc2::rc::autoreleasepool(|_| {
            for (layers, display, scale) in targets {
                draw(layers, display, scale, view.as_ref(), fade);
            }
        });
    }
    let payload: Box<Payload> = Box::new((targets, view, fade));
    // SAFETY: the callback takes the box back exactly once.
    unsafe {
        dispatch_async_f(
            &raw const _dispatch_main_q as *const c_void,
            Box::into_raw(payload) as *mut c_void,
            draw_all,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secs(seconds: u64) -> Duration {
        Duration::from_secs(seconds)
    }

    fn seen(hints: &mut Hints, now: Instant) -> Option<(u32, bool, bool)> {
        hints.wanted(now, |_| true).map(|w| (w.window, w.paused, w.hint))
    }

    #[test]
    fn the_border_is_grey_only_while_every_chat_of_the_window_waits() {
        let (mut hints, start) = (Hints::default(), Instant::now());
        hints.apply("a", 1, Change::Work(7), start);
        hints.apply("b", 2, Change::Work(7), start);
        hints.apply("a", 3, Change::Wait(true), start);
        assert_eq!(seen(&mut hints, start), Some((7, false, true)));
        hints.apply("b", 4, Change::Wait(true), start);
        assert_eq!(seen(&mut hints, start), Some((7, true, true)));
        // The hint stays and the minute stands still while it waits.
        assert_eq!(seen(&mut hints, start + secs(600)), Some((7, true, true)));
        hints.apply("a", 5, Change::Wait(false), start + secs(600));
        assert_eq!(seen(&mut hints, start + secs(600)), Some((7, false, true)));
    }

    #[test]
    fn the_hint_goes_after_ten_seconds_and_the_border_after_a_minute() {
        let (mut hints, start) = (Hints::default(), Instant::now());
        hints.apply("a", 1, Change::Work(7), start);
        assert_eq!(seen(&mut hints, start), Some((7, false, true)));
        assert_eq!(seen(&mut hints, start + secs(11)), Some((7, false, false)));
        assert_eq!(seen(&mut hints, start + secs(59)), Some((7, false, false)));
        assert_eq!(seen(&mut hints, start + secs(61)), None);
        assert!(hints.chats.is_empty());
    }

    #[test]
    fn an_ended_turn_takes_its_border_and_late_messages_do_not_bring_it_back() {
        let (mut hints, start) = (Hints::default(), Instant::now());
        hints.apply("a", 1, Change::Work(7), start);
        hints.apply("a", 3, Change::Wait(true), start);
        hints.apply("a", 4, Change::End, start);
        hints.apply("a", 2, Change::Work(7), start);
        assert_eq!(seen(&mut hints, start), None);
        hints.apply("a", 5, Change::Work(9), start);
        assert_eq!(seen(&mut hints, start), Some((9, false, true)));
    }

    #[test]
    fn a_window_that_is_not_visible_hands_over_to_the_one_worked_in_before() {
        let (mut hints, start) = (Hints::default(), Instant::now());
        hints.apply("a", 1, Change::Work(7), start);
        hints.apply("b", 2, Change::Work(9), start);
        assert_eq!(hints.wanted(start, |_| true).map(|w| w.window), Some(9));
        assert_eq!(hints.wanted(start, |window| window != 9).map(|w| w.window), Some(7));
        assert_eq!(hints.wanted(start, |_| false), None);
    }

    #[test]
    fn the_border_glows_around_windows_of_every_size() {
        use objc2::{class, msg_send};
        use objc2_foundation::{NSPoint, NSRect, NSSize};
        objc2::rc::autoreleasepool(|_| unsafe {
            let root: Id = msg_send![class!(CALayer), new];
            let area = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(1000.0, 800.0));
            let _: () = msg_send![root, setFrame: area];
            let layers = create_layers(root);
            for (width, height) in [(600.0, 400.0), (1000.0, 800.0), (12.0, 5.0), (1.0, 1.0)] {
                let view = View {
                    window: 1,
                    bounds: [10.0, 10.0, width, height],
                    language: "en".into(),
                    paused: false,
                    hint: false,
                };
                draw(layers, (0.0, 0.0), 2.0, Some(&view), false);
                for layer in layers.glows {
                    let path: *const CGPath = msg_send![layer as Id, shadowPath];
                    let colour: *const CGColor = msg_send![layer as Id, shadowColor];
                    assert!(!path.is_null() && !colour.is_null(), "{width} x {height}");
                }
            }
            let _: () = msg_send![root, release];
        });
    }

    #[test]
    fn the_words_follow_the_width_and_the_language() {
        assert_eq!(words_for(800.0, "en", false), Some("DeepSeek Harness is operating"));
        assert_eq!(words_for(359.0, "de", true), Some("Pausiert"));
        assert_eq!(words_for(179.0, "en", false), None);
        for language in ["zh", "ja", "es", "fr", "de", "ru", "pt"] {
            assert_ne!(words(language, false), words("en", false));
            assert_ne!(words(language, true), words("en", true));
        }
        assert!(icon(true, 2.0).is_some() && icon(false, 2.0).is_some());
    }
}
