//! The browser's end of Live View. It offers what the Mac app takes from the
//! computer-use provider and from the screen capture, so the Mac app's own
//! view (`app/live_view.rs`) runs here unchanged: the chat's window, takeover,
//! input in order, and pictures. All of it goes over one channel to the Mac,
//! `liveView/follow`, open only while a followed chat's turn runs.
use gpui::{BackgroundExecutor, Instant};
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::{JsCast as _, JsValue, closure::Closure};
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_futures::JsFuture;
#[cfg(target_arch = "wasm32")]
use web_sys::{OffscreenCanvas, OffscreenCanvasRenderingContext2d};

/// The provider's own types and wire form.
#[allow(dead_code)]
#[path = "../../../../crates/experimental/computer-use-cua-driver-native/src/provider/live/events.rs"]
mod events;
pub(crate) use events::{Button, Input, Phase, Raw, Target};

use crate::transport::Mux;

/// Live View capabilities advertised by the connected Host.
#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) struct Rollout {
    pub preview: bool,
    pub manual: bool,
    pub follow: bool,
    pub stream: bool,
}

/// One followed chat.
#[derive(Default)]
struct Link {
    mux: Option<Mux>,
    /// When the channel failed; it is opened again after [`RETRY`].
    lost: Option<Instant>,
    target: Option<Target>,
    #[cfg(windows)]
    feedback: Option<([f64; 2], String)>,
    /// The last command sent, and what the target will be once it is done.
    sent: u64,
    ahead: Option<(u64, Ahead)>,
    pictures: Option<Rc<Pictures>>,
}

#[derive(Clone, Copy, PartialEq)]
enum Ahead {
    Paused(bool),
    Stopped,
}

const RETRY: Duration = Duration::from_secs(2);

#[derive(Default)]
struct State {
    links: HashMap<String, Link>,
    can: Rollout,
    /// Tells the shown page that a chat's window changed.
    changed: Option<Rc<dyn Fn()>>,
    watches: u64,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

/// The chat's window as the person's last command leaves it, so a takeover
/// does not wait for the Mac's answer. A refusal arrives as the old state.
fn ahead_of(target: Option<&Target>, ahead: Option<Ahead>) -> Option<Target> {
    let mut target = target?.clone();
    match ahead {
        Some(Ahead::Stopped) => return None,
        Some(Ahead::Paused(paused)) => {
            target.paused = paused;
            target.input_failed &= !paused;
        }
        None => {}
    }
    Some(target)
}

impl Link {
    fn shown(&self) -> Option<Target> {
        ahead_of(self.target.as_ref(), self.ahead.map(|(_, ahead)| ahead))
    }

    /// Send a command about the window the person sees. False when that is
    /// no longer the chat's window.
    fn act(&mut self, expected: &Target, action: &str, size: Value, ahead: Option<Ahead>) -> bool {
        if self.shown().is_none_or(|now| now.generation != expected.generation) {
            return false;
        }
        self.sent += 1;
        let command = json!({ "do": {
            "n": self.sent, "generation": expected.generation, "action": action, "size": size,
        } });
        if !self.send(command) {
            return false;
        }
        if let Some(ahead) = ahead {
            self.ahead = Some((self.sent, ahead));
        }
        true
    }

    fn send(&self, command: Value) -> bool {
        self.mux.as_ref().is_some_and(|mux| mux.send(command).is_ok())
    }
}

fn with_link<R>(session: &str, act: impl FnOnce(&mut Link) -> R) -> Option<R> {
    STATE.with_borrow_mut(|state| state.links.get_mut(session).map(act))
}

fn changed() {
    // Outside the borrow: the page may read the state at once.
    if let Some(changed) = STATE.with_borrow(|state| state.changed.clone()) {
        changed();
    }
    arrived();
}

/// Call `hook` when a followed chat's window changed.
pub(crate) fn on_change(hook: impl Fn() + 'static) {
    STATE.with_borrow_mut(|state| state.changed = Some(Rc::new(hook)));
    #[cfg(target_arch = "wasm32")]
    let_go_when_left();
}

/// End every channel when the person leaves the page. The browser may keep a
/// left page and its connection, but runs none of its timers, so the Mac
/// would go on taking pictures and keep the window for it.
#[cfg(target_arch = "wasm32")]
fn let_go_when_left() {
    thread_local! {
        static LEFT: Cell<bool> = const { Cell::new(false) };
    }
    let Some(window) = web_sys::window().filter(|_| !LEFT.replace(true)) else { return };
    let left = Closure::<dyn FnMut()>::new(|| {
        let links: Vec<(String, Option<Mux>)> = STATE.with_borrow_mut(|state| {
            state.links.iter_mut().map(|(session, link)| (session.clone(), link.mux.take())).collect()
        });
        for (session, channel) in links {
            drop(channel);
            lose(&session, true);
        }
    });
    let _ = window.add_event_listener_with_callback("pagehide", left.as_ref().unchecked_ref());
    left.forget();
}

/// Follow exactly `sessions`. The Mac ends what a chat left open.
pub(crate) fn follow(sessions: &[String]) {
    let missing: Vec<String> = STATE.with_borrow_mut(|state| {
        state.links.retain(|session, link| {
            sessions.contains(session) && link.lost.is_none_or(|lost| lost.elapsed() < RETRY)
        });
        sessions.iter().filter(|session| !state.links.contains_key(*session)).cloned().collect()
    });
    for session in missing {
        let (heard, failed, ended) = (session.clone(), session.clone(), session.clone());
        let mux = Mux::open_finite(
            "liveView/follow",
            json!({ "sessionId": session }),
            move |said| hear(&heard, said),
            move |_| lose(&failed, true),
            // Computer use is off on the Mac.
            move || lose(&ended, false),
        );
        let lost = mux.is_err().then(Instant::now);
        let link = Link { mux: mux.ok(), lost, ..Link::default() };
        STATE.with_borrow_mut(|state| state.links.insert(session, link));
    }
}

fn lose(session: &str, retry: bool) {
    let pictures = with_link(session, |link| {
        link.target = None;
        #[cfg(windows)]
        { link.feedback = None; }
        link.lost = retry.then(Instant::now);
        link.pictures.take()
    });
    if let Some(pictures) = pictures.flatten() {
        pictures.end("hidden");
    }
    changed();
}

fn hear(session: &str, mut said: Value) {
    if let Some(picture) = said.get_mut("picture").map(Value::take) {
        if let Some(pictures) = with_link(session, |link| link.pictures.clone()).flatten()
            && picture["watch"] == pictures.id
        {
            #[cfg(target_arch = "wasm32")]
            wasm_bindgen_futures::spawn_local(async move { pictures.take(picture).await });
            #[cfg(windows)]
            super::with_app(move |cx| {
                cx.spawn(async move |_| pictures.take(picture).await).detach();
            });
        }
        return;
    }
    if let Some(ended) = said.get("ended") {
        if let Some(pictures) = with_link(session, |link| link.pictures.clone()).flatten()
            && ended["watch"] == pictures.id
        {
            pictures.end(ended["reason"].as_str().unwrap_or("capture"));
            arrived();
        }
        return;
    }
    let can = |name: &str| said["can"][name] == true;
    let can = Rollout {
        preview: can("preview"),
        manual: can("manual"),
        follow: can("follow"),
        stream: can("stream"),
    };
    let capabilities_changed = STATE.with_borrow_mut(|state| {
        let previous = state.can;
        state.can = can;
        previous != can
    });
    let differs = with_link(session, |link| {
        let before = link.shown();
        link.target = Target::parse(&said["target"]);
        #[cfg(windows)]
        {
            let point = &said["feedback"]["point"];
            link.feedback = point[0].as_f64().zip(point[1].as_f64()).map(|(x, y)| {
                ([x, y], said["feedback"]["typed"].as_str().unwrap_or_default().to_owned())
            });
        }
        if link.ahead.is_some_and(|(n, _)| said["seen"].as_u64().is_some_and(|seen| seen >= n)) {
            link.ahead = None;
        }
        link.shown() != before
    });
    if capabilities_changed || differs == Some(true) {
        changed();
    }
}

pub(crate) fn rollout() -> Rollout {
    STATE.with_borrow(|state| state.can)
}

/// The window the agent of `session` works in, if its turn uses one.
pub(crate) fn target(session: &str) -> Option<Target> {
    STATE.with_borrow(|state| state.links.get(session)?.shown())
}

#[cfg(windows)]
pub(crate) fn feedback(session: &str, target: &Target) -> Option<([f64; 2], String)> {
    with_link(session, |link| {
        let shown = link.shown()?;
        if !shown.paused || shown.input_failed || shown.generation != target.generation {
            return None;
        }
        link.feedback.clone()
    }).flatten()
}

pub(crate) fn take_over(session: &str, target: &Target) -> bool {
    rollout().manual
        && with_link(session, |link| {
            link.shown().is_some_and(|now| !now.busy)
                && link.act(target, "take_over", Value::Null, Some(Ahead::Paused(true)))
        }) == Some(true)
}

pub(crate) fn resume(session: &str, target: &Target) -> bool {
    with_link(session, |link| {
        link.shown().is_some_and(|now| now.paused)
            && link.act(target, "resume", Value::Null, Some(Ahead::Paused(false)))
    }) == Some(true)
}

pub(crate) fn stop(session: &str, target: &Target) {
    with_link(session, |link| link.act(target, "stop", Value::Null, Some(Ahead::Stopped)));
}

pub(crate) fn detach(session: &str, target: &Target) {
    with_link(session, |link| link.act(target, "detach", Value::Null, None));
}

pub(crate) fn frame(session: &str, target: &Target, width: u32, height: u32) {
    with_link(session, |link| link.act(target, "frame", json!([width, height]), None));
}

/// Send one input. All of them go over the one channel, so none waits for,
/// overtakes or replaces another.
pub(crate) fn input(session: &str, target: &Target, input: Input) -> bool {
    with_link(session, |link| {
        link.send(json!({ "input": { "generation": target.generation, "event": input.json() } }))
    }) == Some(true)
}

/// Limits of a picture's long edge, in pixels.
pub(crate) const MIN_EDGE: u32 = 320;
pub(crate) const MAX_EDGE: u32 = 2560;

/// One picture in the order GPUI paints.
pub(crate) struct Frame {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

/// The pictures of one open view.
struct Pictures {
    id: u64,
    session: String,
    latest: RefCell<Option<Frame>>,
    ended: RefCell<Option<String>>,
    /// Pictures that began to decode, and the newest one done.
    begun: Cell<u64>,
    done: Cell<u64>,
}

impl Pictures {
    fn end(&self, reason: &str) {
        self.ended.borrow_mut().get_or_insert_with(|| reason.to_owned());
    }

    /// Let the Mac send another picture.
    fn taken(&self) {
        with_link(&self.session, |link| link.send(json!({ "taken": { "id": self.id } })));
    }

    async fn take(self: Rc<Self>, picture: Value) {
        let order = self.begun.get() + 1;
        self.begun.set(order);
        let frame = match picture["data"].as_str() {
            Some(data) => decode(data).await.ok(),
            None => None,
        };
        // Two decode at once: an older one that is done last is not shown.
        let fresh = frame.filter(|_| order > self.done.get() && self.ended.borrow().is_none());
        let Some(frame) = fresh else {
            self.taken();
            return;
        };
        self.done.set(order);
        if self.latest.replace(Some(frame)).is_some() {
            self.taken();
        }
        arrived();
    }
}

/// Decode a JPEG with the browser, off the page's thread.
#[cfg(target_arch = "wasm32")]
async fn decode(data: &str) -> Result<Frame, JsValue> {
    thread_local! {
        static CANVAS: RefCell<Option<(OffscreenCanvas, OffscreenCanvasRenderingContext2d)>> = const { RefCell::new(None) };
    }
    let bytes = super::base64_decode(data).ok_or("not base64")?;
    let parts = js_sys::Array::of1(&js_sys::Uint8Array::from(bytes.as_slice()));
    let blob = web_sys::Blob::new_with_u8_array_sequence(&parts)?;
    let window = web_sys::window().ok_or("no window")?;
    let bitmap: web_sys::ImageBitmap =
        JsFuture::from(window.create_image_bitmap_with_blob(&blob)?).await?.dyn_into()?;
    let (width, height) = (bitmap.width(), bitmap.height());
    let mut bgra = CANVAS.with_borrow_mut(|canvas| {
        if canvas.is_none() {
            let new = OffscreenCanvas::new(width, height)?;
            let options = js_sys::Object::new();
            js_sys::Reflect::set(&options, &"willReadFrequently".into(), &true.into())?;
            js_sys::Reflect::set(&options, &"alpha".into(), &false.into())?;
            let context = new.get_context_with_context_options("2d", &options)?.ok_or("no canvas")?.dyn_into()?;
            *canvas = Some((new, context));
        }
        let (canvas, context) = canvas.as_ref().ok_or("no canvas")?;
        if (canvas.width(), canvas.height()) != (width, height) {
            canvas.set_width(width);
            canvas.set_height(height);
        }
        context.draw_image_with_image_bitmap(&bitmap, 0., 0.)?;
        let pixels = context.get_image_data(0., 0., width.into(), height.into())?;
        Ok::<_, JsValue>(pixels.data().0)
    })?;
    bitmap.close();
    for pixel in bgra.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
    Ok(Frame { width, height, bgra })
}

#[cfg(windows)]
async fn decode(data: &str) -> Result<Frame, String> {
    let bytes = super::base64_decode(data).ok_or("Invalid preview data")?;
    let mut pixels = image::load_from_memory(&bytes).map_err(|error| error.to_string())?.into_rgba8();
    let (width, height) = pixels.dimensions();
    for pixel in pixels.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Ok(Frame { width, height, bgra: pixels.into_raw() })
}

thread_local! {
    static WAITING: RefCell<Option<futures::channel::oneshot::Sender<()>>> = const { RefCell::new(None) };
    static ARRIVED: Cell<bool> = const { Cell::new(false) };
}

/// A picture or a new state is there: the open view looks at once.
fn arrived() {
    if WAITING.take().is_none_or(|waiting| waiting.send(()).is_err()) {
        ARRIVED.set(true);
    }
}

/// Wait for a picture or a new state, at most `longest`.
pub(crate) async fn arrival(executor: BackgroundExecutor, longest: Duration) {
    if ARRIVED.take() {
        return;
    }
    let (sender, waiting) = futures::channel::oneshot::channel();
    WAITING.set(Some(sender));
    futures::future::select(waiting, Box::pin(executor.timer(longest))).await;
}

#[cfg(target_arch = "wasm32")]
fn hidden() -> bool {
    web_sys::window().and_then(|window| window.document()).is_some_and(|document| document.hidden())
}

#[cfg(windows)]
fn hidden() -> bool {
    super::desktop_windows::hidden()
}

/// Pictures of a chat's window while a Live View shows it. The Mac captures
/// only between [`Self::start`] and the drop, and only for a page in sight.
pub(crate) struct Capture {
    pictures: Rc<Pictures>,
    asked: (u32, u32),
    /// Since when the page is out of sight.
    hidden: Option<Instant>,
}

const FIRST_RATE: u32 = 30;
/// A page out of sight for less than this keeps its view and its takeover,
/// as after a look at another tab. It takes no picture in that time.
const OUT_OF_SIGHT: Duration = Duration::from_secs(3);

impl Capture {
    pub(crate) fn start(session: &str, target: &Target, edge: u32) -> Result<Self, String> {
        if hidden() {
            return Err("hidden".into());
        }
        let id = STATE.with_borrow_mut(|state| {
            state.watches += 1;
            state.watches
        });
        let pictures = Rc::new(Pictures {
            id,
            session: session.to_owned(),
            latest: RefCell::default(),
            ended: RefCell::default(),
            begun: Cell::new(0),
            done: Cell::new(0),
        });
        let edge = edge.clamp(MIN_EDGE, MAX_EDGE);
        let sent = with_link(session, |link| {
            link.pictures = Some(pictures.clone());
            link.send(json!({ "watch": {
                "id": id, "generation": target.generation, "edge": edge, "rate": FIRST_RATE,
            } }))
        });
        if sent != Some(true) {
            return Err("hidden".into());
        }
        Ok(Self { pictures, asked: (edge, FIRST_RATE), hidden: None })
    }

    /// The Mac checks the window again before each input it sends on.
    pub(crate) fn check_target(&mut self) -> Result<(), String> {
        self.pictures.ended.borrow().clone().map_or(Ok(()), Err)
    }

    fn tune(&mut self, edge: u32, rate: u32) {
        if self.asked != (edge, rate) {
            self.asked = (edge, rate);
            let tune = json!({ "tune": { "id": self.pictures.id, "edge": edge, "rate": rate } });
            with_link(&self.pictures.session, |link| link.send(tune));
        }
    }

    pub(crate) fn resize(&mut self, edge: u32) {
        self.tune(edge.clamp(MIN_EDGE, MAX_EDGE), self.asked.1);
    }

    pub(crate) fn set_rate(&mut self, rate: u32) {
        self.tune(self.asked.0, rate);
    }

    pub(crate) fn poll(&mut self) -> Result<Option<Frame>, String> {
        self.check_target()?;
        if hidden() {
            let since = *self.hidden.get_or_insert_with(Instant::now);
            return if since.elapsed() < OUT_OF_SIGHT { Ok(None) } else { Err("hidden".into()) };
        }
        self.hidden = None;
        let frame = self.pictures.latest.take();
        if frame.is_some() {
            self.pictures.taken();
        }
        Ok(frame)
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.pictures.end("hidden");
        with_link(&self.pictures.session, |link| {
            if link.pictures.as_ref().is_some_and(|open| open.id == self.pictures.id) {
                link.pictures = None;
            }
            link.send(json!({ "unwatch": { "id": self.pictures.id } }))
        });
    }
}
