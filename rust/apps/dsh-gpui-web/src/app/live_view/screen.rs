//! One replaceable BGRA image and a focused, explicitly armed input surface.
use super::aim::{self, Glide};
use super::zoom::Zoom;
use super::{Label, Next, Target, live, next, rollout, same_window};
use crate::platform::live_capture::{Capture, MAX_EDGE, MIN_EDGE};
use dsh_ui_prelude::touch as finger;
use gpui::{
    App, Bounds, Context, Corners, ElementInputHandler, EntityInputHandler, FocusHandle, Instant, KeyUpEvent, Keystroke,
    Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ObjectFit, PinchEvent, Pixels, Point, Render,
    RenderImage, ScrollDelta, ScrollWheelEvent, TouchPhase, UTF16Selection, Window, div, img, prelude::*, px,
};
use std::{
    cell::Cell,
    collections::BTreeSet,
    ops::Range,
    rc::Rc,
    sync::Arc,
    time::Duration,
};

type Rect = Bounds<Pixels>;
type Position = Point<Pixels>;

struct Press {
    at: Position,
    rect: Rect,
    start: Instant,
    /// Pressed before the person had taken over: the gesture hands control
    /// over, and only a click on a still-valid view is delivered.
    handoff: bool,
}

/// The input a gesture that took control may still deliver: a click, once.
/// A drag or scroll began before the handoff finished, so it is dropped.
fn after_handoff(gesture: Option<live::Input>) -> Option<live::Input> {
    gesture.filter(|input| matches!(input, live::Input::Click { .. }))
}

impl Press {
    /// Commit a single complete gesture on release, never an orphaned mouse-down.
    /// A resize, closed preview or release in the letterbox cancels the gesture.
    fn release(self, current: Option<Rect>, at: Position) -> Option<live::Input> {
        if current != Some(self.rect) {
            return None;
        }
        let from = normalized(self.rect, self.at)?;
        let to = normalized(self.rect, at)?;
        let moved = f32::from(at.x - self.at.x).hypot(f32::from(at.y - self.at.y));
        Some(if moved < 3. {
            live::Input::Click { x: to.0, y: to.1 }
        } else {
            live::Input::Drag {
                from,
                to,
                duration_ms: self.start.elapsed().as_millis().clamp(50, 2500) as u64,
            }
        })
    }
}

pub(in crate::app) struct Screen {
    session: String,
    pub(super) target: Target,
    pub(super) manual: bool,
    pub(super) input_rejected: bool,
    /// Keep this window while the agent works in another one.
    pub(super) pinned: bool,
    /// The application the agent works in while this pinned window shows.
    pub(super) elsewhere: Option<String>,
    /// Why the last gesture on the view did nothing, until the next input.
    pub(super) hint: Option<Label>,
    report_changed: bool,
    capture: Option<Capture>,
    started: Instant,
    image: Option<Arc<RenderImage>>,
    rect: Rc<Cell<Option<Rect>>>,
    /// The picture's place before it is magnified, and the pane around it.
    frame: Rc<Cell<Option<(Rect, Rect)>>>,
    zoom: Zoom,
    /// The agent's pointer on its way to the latest aim.
    glide: Option<Glide>,
    /// The middle between two fingers on the picture.
    pinched: Option<Position>,
    focus: FocusHandle,
    _blur: gpui::Subscription,
    press: Option<Press>,
    wheel: f32,
    /// Streamed input: the button and keys the person holds in the window,
    /// and where the pointer last was, for releases.
    pressed: Option<live::Button>,
    held: BTreeSet<String>,
    last_at: (f64, f64),
    size: Sizing,
    /// The largest frame this layout asks for.
    pub(super) ceiling: u32,
}

/// The capture's frame size follows the pane. A new size is asked for only
/// after the pane has kept it for `SETTLE`, so a window drag or a layout
/// animation reconfigures the stream once.
#[derive(Debug)]
struct Sizing {
    asked: u32,
    seen: Option<(u32, Instant)>,
}

const SETTLE: Duration = Duration::from_millis(250);
/// The first frame's long edge, before the pane has been laid out.
#[cfg(not(target_arch = "wasm32"))]
pub(super) const FIRST_EDGE: u32 = 2048;

/// Long-edge ceilings: a 1440p-class frame in the chat row, up to the bridge
/// limit when the view is expanded or docked.
#[cfg(not(target_arch = "wasm32"))]
pub(super) const ROW_EDGE: u32 = 2560;

/// Frames are captured this much larger than they are shown, so text stays
/// sharp after scaling. The window's own pixel size is still the limit.
#[cfg(not(target_arch = "wasm32"))]
const OVERSAMPLE: f32 = 1.5;

// A page's pictures are packed, sent and unpacked, so they have the size
// they are shown at and no more.
#[cfg(target_arch = "wasm32")]
pub(super) const FIRST_EDGE: u32 = 1408;
#[cfg(target_arch = "wasm32")]
pub(super) const ROW_EDGE: u32 = 1600;
#[cfg(target_arch = "wasm32")]
const OVERSAMPLE: f32 = 1.;

/// Frames per second while the person watches, and while they drive the
/// window after Take over.
const WATCHING_RATE: u32 = 30;
const DRIVING_RATE: u32 = 60;
/// How often the view polls for a frame at those rates.
#[cfg(not(target_arch = "wasm32"))]
pub(super) const POLL_WATCHING: Duration = Duration::from_millis(33);
#[cfg(not(target_arch = "wasm32"))]
pub(super) const POLL_DRIVING: Duration = Duration::from_millis(16);
// A page is told of each picture, so it looks by itself only now and then:
// whether it is still in sight and the first picture came.
#[cfg(target_arch = "wasm32")]
pub(super) const POLL_WATCHING: Duration = Duration::from_millis(500);
#[cfg(target_arch = "wasm32")]
pub(super) const POLL_DRIVING: Duration = Duration::from_millis(250);
pub(super) const LARGE_EDGE: u32 = MAX_EDGE;

/// The long edge, in pixels, to capture for an image shown `shown` device
/// pixels long: rounded up to 128 so small pane changes keep the stream.
fn edge_for(shown: f32, ceiling: u32) -> u32 {
    let edge = (shown.max(0.).ceil() as u32).div_ceil(128) * 128;
    edge.clamp(MIN_EDGE, ceiling.clamp(MIN_EDGE, MAX_EDGE))
}

impl Sizing {
    fn new(asked: u32) -> Self {
        Self { asked, seen: None }
    }

    /// The edge to ask the capture for now, if any.
    fn settle(&mut self, want: u32, now: Instant) -> Option<u32> {
        if want == self.asked {
            self.seen = None;
            return None;
        }
        match self.seen {
            Some((seen, since)) if seen == want => {
                if now.duration_since(since) < SETTLE {
                    return None;
                }
                self.asked = want;
                self.seen = None;
                Some(want)
            }
            _ => {
                self.seen = Some((want, now));
                None
            }
        }
    }
}

fn normalized(rect: Rect, point: Position) -> Option<(f64, f64)> {
    let x = (point.x - rect.origin.x) / rect.size.width;
    let y = (point.y - rect.origin.y) / rect.size.height;
    ((0.0..1.0).contains(&x) && (0.0..1.0).contains(&y)).then_some((x.into(), y.into()))
}

/// Trackpad pixels of scroll for a whole pinch, as zoom with Control.
const PINCH_PIXELS: f64 = 400.;

fn modifiers(m: &Modifiers) -> Vec<&'static str> {
    [(m.platform, "command"), (m.shift, "shift"), (m.alt, "option"), (m.control, "control")]
        .into_iter()
        .filter_map(|(held, name)| held.then_some(name))
        .collect()
}

fn stream_button(button: MouseButton) -> Option<live::Button> {
    match button {
        MouseButton::Left => Some(live::Button::Left),
        MouseButton::Right => Some(live::Button::Right),
        MouseButton::Middle => Some(live::Button::Middle),
        _ => None,
    }
}

fn touch(phase: TouchPhase) -> live::Phase {
    match phase {
        TouchPhase::Started => live::Phase::Began,
        TouchPhase::Moved => live::Phase::Changed,
        TouchPhase::Ended => live::Phase::Ended,
    }
}

/// The driver's name for a key.
fn key_name(key: &Keystroke) -> String {
    match key.key.as_str() {
        "enter" => "return".to_owned(),
        other => other.to_owned(),
    }
}

fn keyboard(key: &Keystroke) -> live::Input {
    let m = key.modifiers;
    if !m.platform && !m.control && !m.alt {
        if key.key == "space" {
            return live::Input::Text(" ".to_owned());
        }
        if let Some(text) =
            key.key_char.as_ref().filter(|s| !s.is_empty() && !s.chars().any(char::is_control))
        {
            return live::Input::Text(text.clone());
        }
    }
    let modifiers = [(m.platform, "cmd"), (m.control, "ctrl"), (m.alt, "option"), (m.shift, "shift")]
        .into_iter()
        .filter(|(held, _)| *held)
        .map(|(_, name)| name.to_owned())
        .collect();
    let name = match key.key.as_str() {
        "enter" => "return",
        other => other,
    };
    live::Input::Key { key: name.to_owned(), modifiers }
}

impl Screen {
    pub(super) fn new(
        session: String,
        target: Target,
        capture: Capture,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        let blur = cx.on_blur(&focus, window, |screen, window, cx| {
            screen.press = None;
            screen.release_held(window, cx);
        });
        cx.on_release(|screen, cx| screen.release(None, cx)).detach();
        Self {
            session,
            target,
            capture: Some(capture),
            started: Instant::now(),
            image: None,
            rect: Default::default(),
            frame: Default::default(),
            zoom: Zoom::default(),
            glide: None,
            pinched: None,
            focus,
            _blur: blur,
            press: None,
            wheel: 0.,
            pressed: None,
            held: BTreeSet::new(),
            last_at: (0.5, 0.5),
            size: Sizing::new(FIRST_EDGE),
            ceiling: ROW_EDGE,
            manual: false,
            input_rejected: false,
            pinned: false,
            elsewhere: None,
            hint: None,
            report_changed: false,
        }
    }

    /// The application this screen shows, for its dock tab.
    pub(in crate::app) fn app(&self) -> &str {
        &self.target.app
    }

    /// Width over height of the latest frame.
    pub(super) fn aspect(&self) -> Option<f32> {
        let size = self.image.as_ref()?.size(0);
        let (width, height) = (size.width.0 as f32, size.height.0 as f32);
        (width >= 1. && height >= 1.).then_some(width / height)
    }

    pub(super) fn ready(&self) -> bool {
        self.image.is_some()
    }
    pub(super) fn focused(&self, window: &Window) -> bool {
        self.focus.is_focused(window)
    }

    fn release(&mut self, window: Option<&mut Window>, cx: &mut App) {
        self.rect.set(None);
        self.press = None;
        self.manual = false;
        if self.capture.is_some() {
            live::detach(&self.session, &self.target);
            self.capture = None;
        }
        if let Some(image) = self.image.take() {
            cx.drop_image(image, window);
        }
    }

    /// Let go of what the person held, before the picture is shown elsewhere.
    pub(super) fn let_go(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.release_held(window, cx);
        if self.focused(window) {
            window.blur();
        }
        self.rect.set(None);
        self.press = None;
    }

    /// Show the stream in another window. `window` is the one it was painted
    /// in: its picture is dropped there, and what the person held there is
    /// let go. The new capture follows the new window's visibility.
    #[cfg(target_os = "macos")]
    pub(super) fn rehost(&mut self, capture: Capture, window: &mut Window, cx: &mut Context<Self>) {
        self.let_go(window, cx);
        if let Some(image) = self.image.take() {
            cx.drop_image(image, Some(window));
        }
        self.capture = Some(capture);
        self.started = Instant::now();
        cx.notify();
    }

    pub(super) fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.focused(window) {
            window.blur();
        }
        self.release(Some(window), cx);
    }

    /// Follow the chat's target. A pinned screen keeps its window when the
    /// agent moves to another one, but its input is disarmed: Take Over and
    /// manual input belong to the window the agent is working in.
    pub(super) fn sync_target(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let now = live::target(&self.session);
        match next(&self.target, self.pinned, now.as_ref()) {
            Next::Close | Next::Moved => return false,
            Next::Elsewhere(app) => {
                if self.elsewhere.as_deref() != Some(app.as_str()) {
                    self.elsewhere = Some(app);
                    self.disarm(window);
                    self.report_changed = true;
                    cx.notify();
                }
                return true;
            }
            Next::Keep => {}
        }
        if self.elsewhere.take().is_some() {
            self.report_changed = true;
            cx.notify();
        }
        let Some(target) = now else { return false };
        if target != self.target {
            if !same_window(&target, &self.target) {
                self.zoom = Zoom::default();
                self.glide = None;
            }
            self.target = target;
            if !self.target.paused || self.target.input_failed {
                self.disarm(window);
            }
            self.report_changed = true;
            cx.notify();
        }
        true
    }

    fn disarm(&mut self, window: &mut Window) {
        // The helper releases what is still held when the input lane closes.
        self.pressed = None;
        self.held.clear();
        self.manual = false;
        self.hint = None;
        self.press = None;
        self.wheel = 0.;
        self.input_rejected = false;
        if self.focused(window) {
            window.blur();
        }
    }

    pub(super) fn arm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.sync_target(window, cx)
            && self.elsewhere.is_none()
            && self.target.paused
            && !self.target.input_failed
            && let Some(image) = &self.image
        {
            let size = image.size(0);
            live::frame(&self.session, &self.target, size.width.into(), size.height.into());
            self.manual = true;
            cx.notify();
        }
    }

    pub(super) fn tick(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Result<bool, String> {
        if !self.sync_target(window, cx) {
            return Err("target".into());
        }
        // The browser takes the keyboard and pointer away without key and
        // button releases, for another tab or application.
        #[cfg(target_arch = "wasm32")]
        if !window.is_window_active() {
            self.release_held(window, cx);
        }
        let changed = std::mem::take(&mut self.report_changed);
        if let Some(rect) = self.rect.get() {
            let shown = f32::from(rect.size.width.max(rect.size.height)) * window.scale_factor();
            let ceiling = if self.zoom.magnified() { LARGE_EDGE } else { self.ceiling };
            if let Some(edge) = self.size.settle(edge_for(shown * OVERSAMPLE, ceiling), Instant::now())
                && let Some(capture) = &mut self.capture
            {
                #[cfg(not(target_arch = "wasm32"))]
                eprintln!("DSH live view: frame edge {edge} px for {shown:.0} px shown");
                capture.resize(edge);
            }
        }
        if let Some(capture) = &mut self.capture {
            capture.set_rate(if self.manual { DRIVING_RATE } else { WATCHING_RATE });
        }
        let Some(frame) = self.capture.as_mut().ok_or("hidden")?.poll()? else {
            if !self.ready() && self.started.elapsed() > Duration::from_secs(10) {
                return Err("capture".into());
            }
            return Ok(changed);
        };
        let pixels = image::RgbaImage::from_raw(frame.width, frame.height, frame.bgra).ok_or("display")?;
        // GPUI consumes BGRA directly. No encode/decode or channel-copy pass.
        let next = Arc::new(RenderImage::new([image::Frame::new(pixels)]));
        let resized = self.image.as_ref().is_none_or(|old| old.size(0) != next.size(0));
        if resized {
            self.press = None;
            self.rect.set(None);
            live::frame(&self.session, &self.target, frame.width, frame.height);
        }
        if let Some(old) = self.image.replace(next) {
            cx.drop_image(old, Some(window));
        }
        cx.notify();
        Ok(changed || resized)
    }

    fn send(&mut self, input: live::Input, window: &mut Window, cx: &mut Context<Self>) {
        self.deliver(input, true, window, cx);
    }

    /// `active`: the input needs DSH to be the active application. Releases
    /// of held keys and buttons do not.
    fn deliver(&mut self, input: live::Input, active: bool, window: &mut Window, cx: &mut Context<Self>) {
        if (active && !window.is_window_active())
            || !self.manual
            || self.elsewhere.is_some()
            || self.rect.get().is_none()
            || !self.ready()
        {
            return;
        }
        let Some(target) = live::target(&self.session)
            .filter(|now| now.paused && !now.input_failed && same_window(now, &self.target))
        else {
            return;
        };
        let Some(capture) = &mut self.capture else { return };
        if capture.check_target().is_err() {
            self.close(window, cx);
            return;
        }
        self.set_hint(None);
        let rejected = !live::input(&self.session, &target, input);
        if rejected != self.input_rejected {
            self.input_rejected = rejected;
            self.report_changed = true;
        }
    }

    pub(super) fn key(&mut self, key: &Keystroke, window: &mut Window, cx: &mut Context<Self>) {
        if key.key == "escape" {
            window.blur();
            self.press = None;
            return;
        }
        if !self.focused(window) {
            return;
        }
        if !self.streaming() {
            self.send(keyboard(key), window, cx);
            return;
        }
        let raw = match keyboard(key) {
            live::Input::Text(text) => live::Raw::Text(text),
            _ => {
                let name = key_name(key);
                let repeat = !self.held.insert(name.clone());
                live::Raw::Key { key: name, down: true, repeat, modifiers: modifiers(&key.modifiers) }
            }
        };
        // A Mac browser never reports the release of a key pressed with
        // Command, so such a key is let go at once.
        #[cfg(target_arch = "wasm32")]
        let release = match &raw {
            live::Raw::Key { key, modifiers, .. } if modifiers.contains(&"command") => {
                self.held.remove(key);
                Some(live::Raw::Key { key: key.clone(), down: false, repeat: false, modifiers: modifiers.clone() })
            }
            _ => None,
        };
        self.send(live::Input::Raw(raw), window, cx);
        #[cfg(target_arch = "wasm32")]
        if let Some(release) = release {
            self.send(live::Input::Raw(release), window, cx);
        }
    }

    fn key_up(&mut self, event: &KeyUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        let name = key_name(&event.keystroke);
        if self.streaming() && self.held.remove(&name) {
            let modifiers = modifiers(&event.keystroke.modifiers);
            self.deliver(live::Input::Raw(live::Raw::Key { key: name, down: false, repeat: false, modifiers }), false, window, cx);
        }
    }

    /// Streamed input is on: every pointer, trackpad and key event goes to
    /// the window after Take over.
    fn streaming(&self) -> bool {
        self.manual && rollout().stream
    }

    /// Release what the person holds in the window: on blur, Escape, and
    /// before the view or its input closes. The helper releases the rest
    /// when the lane closes.
    fn release_held(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (x, y) = self.last_at;
        let mut releases: Vec<_> = std::mem::take(&mut self.held)
            .into_iter()
            .map(|key| live::Raw::Key { key, down: false, repeat: false, modifiers: Vec::new() })
            .collect();
        if let Some(button) = self.pressed.take() {
            releases.push(live::Raw::Press { x, y, button, down: false, modifiers: Vec::new() });
        }
        for raw in releases {
            self.deliver(live::Input::Raw(raw), false, window, cx);
        }
    }

    /// Where a streamed pointer event lands: inside the image, or clamped to
    /// its edge while a button is held.
    fn stream_point(&self, position: Position) -> Option<(f64, f64)> {
        let rect = self.rect.get()?;
        normalized(rect, position).or_else(|| {
            self.pressed.is_some().then(|| {
                let x = ((position.x - rect.origin.x) / rect.size.width).clamp(0., 0.9999);
                let y = ((position.y - rect.origin.y) / rect.size.height).clamp(0., 0.9999);
                (f64::from(x), f64::from(y))
            })
        })
    }

    fn stream_press(&mut self, button: MouseButton, position: Position, down: bool, modifiers: &Modifiers, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(button) = stream_button(button) else { return false };
        if down {
            let Some(at) = self.rect.get().and_then(|rect| normalized(rect, position)) else { return false };
            if self.pressed.is_some() {
                return true;
            }
            window.focus(&self.focus);
            self.pressed = Some(button);
            self.last_at = at;
            let modifiers = self::modifiers(modifiers);
            self.send(live::Input::Raw(live::Raw::Press { x: at.0, y: at.1, button, down, modifiers }), window, cx);
            return true;
        }
        if self.pressed != Some(button) {
            return false;
        }
        let at = self.stream_point(position).unwrap_or(self.last_at);
        self.pressed = None;
        self.last_at = at;
        let modifiers = self::modifiers(modifiers);
        self.deliver(live::Input::Raw(live::Raw::Press { x: at.0, y: at.1, button, down, modifiers }), false, window, cx);
        true
    }

    fn other_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.streaming() && self.stream_press(event.button, event.position, true, &event.modifiers, window, cx) {
            cx.stop_propagation();
        }
    }

    fn other_up(&mut self, event: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.streaming() && self.stream_press(event.button, event.position, false, &event.modifiers, window, cx) {
            cx.stop_propagation();
        }
    }

    fn moved(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.streaming() || !self.focused(window) {
            return;
        }
        let Some(at) = self.stream_point(event.position) else { return };
        if at == self.last_at {
            return;
        }
        self.last_at = at;
        let modifiers = modifiers(&event.modifiers);
        self.send(live::Input::Raw(live::Raw::Move { x: at.0, y: at.1, modifiers }), window, cx);
    }

    /// Take the keys of the phone's keyboard, which a button opens.
    pub(super) fn type_in(&mut self, window: &mut Window) {
        if self.manual {
            window.focus(&self.focus);
            window.open_soft_keyboard();
        }
    }

    /// Text that a phone's keyboard, its suggestions or its dictation give
    /// without a key.
    fn enter(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        if !self.manual || text.is_empty() {
            return;
        }
        let text = text.to_owned();
        let input = if self.streaming() { live::Input::Raw(live::Raw::Text(text)) } else { live::Input::Text(text) };
        self.send(input, window, cx);
    }

    /// Two fingers magnify the picture and move it.
    fn magnify(&mut self, event: &PinchEvent, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let from = match event.phase {
            TouchPhase::Started => None,
            TouchPhase::Moved => self.pinched,
            TouchPhase::Ended => {
                self.pinched = None;
                return;
            }
        };
        self.pinched = Some(event.position);
        if let Some((fit, pane)) = self.frame.get() {
            let from = from.unwrap_or(event.position);
            self.zoom = self.zoom.pinch(1. + event.delta, from, event.position, fit, pane);
            cx.notify();
        }
    }

    fn pinch(&mut self, event: &PinchEvent, window: &mut Window, cx: &mut Context<Self>) {
        if finger::is() {
            self.magnify(event, cx);
            return;
        }
        if !self.streaming() {
            return;
        }
        let Some((x, y)) = self.rect.get().and_then(|r| normalized(r, event.position)) else { return };
        cx.stop_propagation();
        // Pinching is Control with a trackpad scroll, as in Blender.
        let mut modifiers = modifiers(&event.modifiers);
        if !modifiers.contains(&"control") {
            modifiers.push("control");
        }
        let raw = live::Raw::Scroll {
            x,
            y,
            dx: 0.,
            dy: f64::from(event.delta) * PINCH_PIXELS,
            phase: touch(event.phase),
            momentum: live::Phase::None,
            precise: true,
            modifiers,
        };
        self.send(live::Input::Raw(raw), window, cx);
    }

    fn set_hint(&mut self, hint: Option<Label>) {
        if self.hint != hint {
            self.hint = hint;
            self.report_changed = true;
        }
    }

    /// Whether a gesture on the view may hand control to the person.
    fn may_take_over(&self, window: &Window) -> bool {
        !self.manual
            && window.is_window_active()
            && self.elsewhere.is_none()
            && self.ready()
            && rollout().manual
    }

    /// Take control for a gesture made on the view, then deliver what may
    /// still be delivered. The agent stays paused until Resume.
    fn take_over(&mut self, gesture: Option<live::Input>, window: &mut Window, cx: &mut Context<Self>) {
        if !live::take_over(&self.session, &self.target) {
            self.set_hint(Some(Label::Busy));
            return;
        }
        self.arm(window, cx);
        match after_handoff(gesture).filter(|_| self.manual) {
            Some(click) => self.send(click, window, cx),
            None => self.set_hint(Some(Label::Driving)),
        }
    }

    fn down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.press = None;
        window.keep_soft_keyboard();
        if self.streaming() {
            if self.stream_press(event.button, event.position, true, &event.modifiers, window, cx) {
                cx.stop_propagation();
            } else if self.focused(window) && self.rect.get().is_some_and(|r| normalized(r, event.position).is_none()) {
                window.blur();
            }
            return;
        }
        let Some(rect) = self.rect.get().filter(|r| normalized(*r, event.position).is_some()) else {
            if self.focused(window) {
                window.blur();
            }
            return;
        };
        let handoff = self.may_take_over(window);
        if !(self.manual || handoff) || !window.is_window_active() {
            return;
        }
        window.focus(&self.focus);
        self.press = Some(Press { at: event.position, rect, start: Instant::now(), handoff });
        cx.stop_propagation();
    }

    fn up(&mut self, event: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.streaming() && self.stream_press(event.button, event.position, false, &event.modifiers, window, cx) {
            cx.stop_propagation();
            return;
        }
        let Some(press) = self.press.take() else { return };
        cx.stop_propagation();
        let handoff = press.handoff;
        let gesture = press.release(self.rect.get(), event.position);
        if !self.focused(window) {
            return;
        }
        if handoff {
            self.take_over(gesture, window, cx);
        } else if let Some(input) = gesture {
            self.send(input, window, cx);
        }
    }

    fn scroll(&mut self, event: &ScrollWheelEvent, window: &mut Window, cx: &mut Context<Self>) {
        // A wheel that passes over the view while scrolling the chat is not a
        // deliberate gesture, so only a click on the view takes control.
        if !self.manual {
            if self.zoom.magnified()
                && let Some((fit, pane)) = self.frame.get()
            {
                cx.stop_propagation();
                self.zoom = self.zoom.moved(event.delta.pixel_delta(px(24.)), fit, pane);
                cx.notify();
            }
            return;
        }
        let Some((x, y)) = self.rect.get().and_then(|r| normalized(r, event.position)) else { return };
        cx.stop_propagation();
        if self.streaming() {
            let (dx, dy, precise) = match event.delta {
                ScrollDelta::Pixels(delta) => (f64::from(f32::from(delta.x)), f64::from(f32::from(delta.y)), !event.wheel),
                ScrollDelta::Lines(lines) => (f64::from(lines.x), f64::from(lines.y), false),
            };
            let phase = if precise { touch(event.touch_phase) } else { live::Phase::None };
            let modifiers = modifiers(&event.modifiers);
            let raw = live::Raw::Scroll { x, y, dx, dy, phase, momentum: live::Phase::None, precise, modifiers };
            self.send(live::Input::Raw(raw), window, cx);
            return;
        }
        self.wheel += f32::from(event.delta.pixel_delta(px(24.)).y) / 24.;
        let lines = self.wheel.trunc();
        self.wheel -= lines;
        if lines != 0. {
            self.send(live::Input::Scroll { x, y, delta: lines.clamp(-20., 20.) as i32 }, window, cx);
        }
    }
}

impl Render for Screen {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (rect, frame, zoom) = (self.rect.clone(), self.frame.clone(), self.zoom);
        // The agent's aim in this window, hidden while the person drives or
        // the agent works in another window.
        let pointer = self.target.pointer.filter(|_| !self.manual && self.elsewhere.is_none());
        let glide = pointer.map(|aim| Glide::follow(self.glide, aim.seq, (aim.x, aim.y), Instant::now()));
        if glide.is_some_and(|glide| !glide.same(self.glide)) {
            // The box rests without frames of its own until it goes.
            cx.spawn(async |screen, cx| {
                cx.background_executor().timer(aim::GOES).await;
                _ = screen.update(cx, |_, cx| cx.notify());
            })
            .detach();
        }
        self.glide = glide;
        let (glide, act) = (self.glide, pointer.and_then(|aim| aim.act));
        // A phone keeps its keyboard only for something that takes text.
        let field = (self.manual && finger::is()).then(|| (self.focus.clone(), cx.entity()));
        div()
            .id("live-view-screen")
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(gpui::rgb(0x16171a))
            .flex()
            .items_center()
            .justify_center()
            .when(self.manual, |body| {
                body.track_focus(&self.focus)
                    // Don't let GPUI auto-focus this whole div. Only the actual image
                    // can receive focus, never a click in its letterboxing.
                    .capture_any_mouse_down(|_, window, _| window.prevent_default())
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::down))
                    .on_mouse_down_out(cx.listener(|screen, _, window, _| {
                        if screen.focused(window) {
                            window.blur();
                        }
                    }))
                    .on_mouse_up(MouseButton::Left, cx.listener(Self::up))
                    .on_mouse_up_out(
                        MouseButton::Left,
                        cx.listener(|screen, event: &MouseUpEvent, window, cx| {
                            screen.press = None;
                            if screen.streaming() {
                                screen.stream_press(event.button, event.position, false, &event.modifiers, window, cx);
                            }
                        }),
                    )
                    .on_mouse_down(MouseButton::Right, cx.listener(Self::other_down))
                    .on_mouse_down(MouseButton::Middle, cx.listener(Self::other_down))
                    .on_mouse_up(MouseButton::Right, cx.listener(Self::other_up))
                    .on_mouse_up(MouseButton::Middle, cx.listener(Self::other_up))
                    .on_mouse_up_out(MouseButton::Right, cx.listener(Self::other_up))
                    .on_mouse_up_out(MouseButton::Middle, cx.listener(Self::other_up))
                    .on_mouse_move(cx.listener(Self::moved))
                    .on_key_up(cx.listener(Self::key_up))
            })
            .when(self.manual || finger::is(), |body| {
                body.on_pinch(cx.listener(Self::pinch)).on_scroll_wheel(cx.listener(Self::scroll))
            })
            .when(!self.ready(), |body| body.text_color(gpui::rgb(0xffffff)).child(Label::Loading.text(cx)))
            .when_some(self.image.clone(), |body, image| {
                let size = image.size(0);
                let magnified = zoom.magnified().then(|| image.clone());
                body.children(magnified.is_none().then(|| {
                    // Rounded like the captured window, whose corners arrive filled.
                    img(image).absolute().inset_0().size_full().object_fit(ObjectFit::Contain).rounded(px(8.))
                }))
                .child(
                    gpui::canvas(
                        |_, _, _| (),
                        move |bounds, (), window, cx| {
                            if let Some((focus, screen)) = field {
                                window.handle_input(&focus, ElementInputHandler::new(bounds, screen), cx);
                            }
                            let fit = ObjectFit::Contain.get_bounds(bounds, size);
                            frame.set(Some((fit, bounds)));
                            let fit = zoom.place(fit, bounds);
                            rect.set(Some(fit));
                            if let Some(image) = magnified
                                && let Err(error) =
                                    window.paint_image(fit, Corners::all(px(8. * zoom.factor())), image, 0, false)
                            {
                                log::warn!("live view: {error:?}");
                            }
                            if let Some(glide) = glide {
                                let now = Instant::now();
                                let (x, y) = glide.at(now);
                                let at = gpui::point(
                                    fit.origin.x + fit.size.width * x as f32,
                                    fit.origin.y + fit.size.height * y as f32,
                                );
                                let scale = aim::scale(f32::from(fit.size.width));
                                super::pointer::paint(at, scale, window);
                                let shown = glide.named(now);
                                if let Some(act) = act.filter(|_| shown > 0.) {
                                    aim::paint_name(act, shown, at, scale, fit, window, cx);
                                }
                                if glide.moving(now) {
                                    window.request_animation_frame();
                                }
                            }
                        },
                    )
                    .absolute()
                    .inset_0(),
                )
            })
            .when(zoom.magnified(), |body| {
                body.child(
                    div()
                        .id("live-view-zoom")
                        .absolute()
                        .top(px(8.))
                        .right(px(8.))
                        .flex()
                        .items_center()
                        .h(px(28.))
                        .px(px(10.))
                        .hit_slop(finger::slop(28.), finger::slop(28.))
                        .occlude()
                        .rounded_full()
                        .bg(gpui::rgba(0x000000b3))
                        .text_size(px(12.))
                        .text_color(gpui::rgb(0xffffff))
                        .child(format!("{:.1}×", zoom.factor()))
                        .on_click(cx.listener(|screen, _, _, cx| {
                            cx.stop_propagation();
                            screen.zoom = Zoom::default();
                            cx.notify();
                        })),
                )
            })
    }
}

/// The text goes to the window on the Mac, which alone knows what stands there.
impl EntityInputHandler for Screen {
    fn text_for_range(
        &mut self,
        _: Range<usize>,
        _: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        None
    }

    fn selected_text_range(&mut self, _: bool, _: &mut Window, _: &mut Context<Self>) -> Option<UTF16Selection> {
        Some(UTF16Selection { range: 0..0, reversed: false })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        None
    }

    fn unmark_text(&mut self, _: &mut Window, _: &mut Context<Self>) {}

    fn replace_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.enter(text, window, cx);
    }

    /// A word that is still being composed is not in the window yet.
    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        _: &str,
        _: Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) {
    }

    fn bounds_for_range(
        &mut self,
        _: Range<usize>,
        element: Rect,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Rect> {
        Some(element)
    }

    fn character_index_for_point(&mut self, _: Position, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, size};

    fn at(x: f32, y: f32) -> Position {
        point(px(x), px(y))
    }

    fn fitted(width: u32, height: u32) -> Rect {
        let view = Rect { origin: at(70., 20.), size: size(px(400.), px(400.)) };
        ObjectFit::Contain.get_bounds(view, size(width.into(), height.into()))
    }

    #[test]
    fn live_view_mapping_excludes_bars_and_accounts_for_offset_and_scale() {
        let wide = fitted(1600, 800);
        assert_eq!(normalized(wide, at(70., 120.)), Some((0., 0.)));
        assert_eq!(normalized(wide, at(270., 220.)), Some((0.5, 0.5)));
        assert_eq!(normalized(wide, at(270., 119.)), None);
        assert_eq!(normalized(wide, at(270., 320.)), None);
        let tall = fitted(400, 800);
        assert_eq!(normalized(tall, at(220., 320.)), Some((0.25, 0.75)));
        assert_eq!(normalized(tall, at(169., 20.)), None);
        assert_eq!(normalized(tall, at(370., 20.)), None);
    }

    #[test]
    fn live_view_commits_one_gesture_or_cancels_when_hidden_resized_or_outside() {
        let rect = fitted(1600, 800);
        let press = || Press { at: at(170., 170.), rect, start: Instant::now(), handoff: false };
        assert!(matches!(press().release(Some(rect), at(171., 171.)), Some(live::Input::Click { .. })));
        let end = at(370., 270.);
        let Some(live::Input::Drag { from, to, .. }) = press().release(Some(rect), end) else {
            panic!("expected drag")
        };
        assert_eq!((from, to), ((0.25, 0.25), (0.75, 0.75)));
        assert!(press().release(None, end).is_none());
        assert!(press().release(Some(fitted(400, 800)), end).is_none());
        assert!(press().release(Some(rect), at(370., 88.)).is_none());
    }

    #[test]
    fn a_gesture_that_takes_control_delivers_only_a_click() {
        let rect = fitted(1600, 800);
        let press = || Press { at: at(170., 170.), rect, start: Instant::now(), handoff: true };
        let click = press().release(Some(rect), at(171., 171.));
        assert!(matches!(after_handoff(click), Some(live::Input::Click { .. })));
        let drag = press().release(Some(rect), at(370., 300.));
        assert!(matches!(drag, Some(live::Input::Drag { .. })));
        assert!(after_handoff(drag).is_none());
        // A view that changed under the press delivers nothing.
        assert!(after_handoff(press().release(Some(fitted(800, 800)), at(171., 171.))).is_none());
        assert!(after_handoff(press().release(None, at(171., 171.))).is_none());
    }

    #[test]
    fn the_capture_follows_a_settled_pane_size() {
        assert_eq!(edge_for(0., ROW_EDGE), MIN_EDGE);
        assert_eq!(edge_for(700., ROW_EDGE), 768);
        assert_eq!(edge_for(768., ROW_EDGE), 768);
        // A Retina chat row stays 720p-class; an expanded view gets 1080p-class.
        assert_eq!(edge_for(3000., ROW_EDGE), ROW_EDGE);
        assert_eq!(edge_for(2400., LARGE_EDGE), 2432);
        assert_eq!(edge_for(1800., LARGE_EDGE), 1920);
        assert_eq!(edge_for(5000., LARGE_EDGE), MAX_EDGE);
        let start = Instant::now();
        let mut size = Sizing::new(1024);
        assert_eq!(size.settle(1024, start), None);
        // A pane that keeps changing asks for nothing.
        assert_eq!(size.settle(1536, start), None);
        assert_eq!(size.settle(1664, start + SETTLE), None);
        assert_eq!(size.settle(1664, start + SETTLE + SETTLE / 2), None);
        assert_eq!(size.settle(1664, start + SETTLE * 2), Some(1664));
        assert_eq!(size.settle(1664, start + SETTLE * 3), None);
        // Returning to the asked size before it settles cancels the change.
        assert_eq!(size.settle(768, start + SETTLE * 4), None);
        assert_eq!(size.settle(1664, start + SETTLE * 4), None);
        assert_eq!(size.settle(768, start + SETTLE * 6), None);
        assert_eq!(size.settle(768, start + SETTLE * 7), Some(768));
    }

    #[test]
    fn live_view_preserves_printable_text_and_key_modifiers() {
        let mut k = Keystroke { key: "e".to_owned(), key_char: Some("É".to_owned()), ..Default::default() };
        k.modifiers.shift = true;
        assert!(matches!(keyboard(&k), live::Input::Text(s) if s == "É"));
        k.modifiers.platform = true;
        assert!(
            matches!(keyboard(&k), live::Input::Key { key, modifiers } if key == "e" && modifiers == ["cmd", "shift"])
        );
        let enter =
            Keystroke { key: "enter".to_owned(), key_char: Some("\r".to_owned()), ..Default::default() };
        assert!(matches!(keyboard(&enter), live::Input::Key { key, .. } if key == "return"));
    }

    #[test]
    fn streamed_events_carry_the_drivers_names() {
        let m = Modifiers { platform: true, shift: true, ..Modifiers::default() };
        assert_eq!(modifiers(&m), ["command", "shift"]);
        assert_eq!(stream_button(MouseButton::Middle), Some(live::Button::Middle));
        assert_eq!(stream_button(MouseButton::Navigate(gpui::NavigationDirection::Back)), None);
        assert_eq!(touch(TouchPhase::Started), live::Phase::Began);
        assert_eq!(key_name(&Keystroke::parse("enter").unwrap()), "return");
    }
}
