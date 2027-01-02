//! Input streams: a person's pointer, trackpad and keys from Live View, and
//! the agent's gestures, delivered in order to one window.
//!
//! Each stream gets one thread that owns the driver's interactive input
//! session, so batches reach the window in the order DSH sent them. The
//! thread remembers held keys and the pressed button, and releases them when
//! DSH closes the stream, when the session fails and when the helper exits.
//!
//! A stream is the person's or the agent's (`"agent": true`), so closing one
//! never releases what the other holds. It delivers in the background unless
//! `"foreground": true`, which moves the real pointer and types through the
//! keyboard queue. A foreground stream may name a screen `region` (`[x, y,
//! width, height]` in points) instead of a window, for a drag from one
//! window to another; its coordinates are then fractions of the region.
//! Applications built on Chromium never get button presses from the person's
//! background stream: that press can crash their pages, so DSH keeps its
//! accessibility press path for them. The agent's background stream presses in
//! a Chromium browser or an Electron application with the events the driver's
//! background drag uses, and gets no presses in others built on Chromium. A
//! drag and drop it starts there is over before the request is answered.
//! Before its first press or key it selects its window inside the application,
//! without raising it: the first press on a window that is not selected would
//! only select it.
//! In the application the person has in front, the window they use is selected
//! again before the request is answered.
//!
//! An agent's request may pace itself: a `{"t": "wait", "ms": N}` between its
//! events holds the thread that long. The thread looks for a stop between
//! events, releases what is held when there is one, and answers how many
//! events it sent. A request across windows may name what must still hold
//! before every batch of its events (`"check"`): where its windows are and
//! which window is on top at the points it aims at, as `window_info` gave them.
//! A request with a `session` also tells the host's Live View of that chat
//! where its pointer is while it runs.
//!
//! A request with `follow` draws: its events name the item they belong to
//! (`"n"`) and those of a stroke say so (`"line"`). [`crate::follow`] corrects
//! where a stroke goes while it is sent. The request ends before the next item
//! when the canvas has to be found again, and says so (`"lost"`).

use std::collections::{BTreeSet, HashMap, VecDeque};
use std::path::Path;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use cua_driver_core::batch_stop::Stop;
use platform_macos::ax::bindings::app_counts_itself_active;
use platform_macos::input::interactive::{
    GesturePhase, InteractiveDeliveryMode, InteractiveInputBatch, InteractiveInputConfig, InteractiveInputEvent,
    InteractiveInputSession, KeyState, Modifier, Pen, PointerButton, PointerPhase,
};
use platform_macos::input::skylight::{post_window_key_records, select_window};
use serde_json::{Value, json};

use crate::follow::Hand;
use crate::macos::{finish, say, window_info};

/// Events in one batch the driver takes, and the longest text or key name.
const MAX_EVENTS: usize = 128;
/// Events and waits in one request of the agent, and its waits together.
const MAX_PACED: usize = 8192;
const MAX_WAITS: Duration = Duration::from_secs(90);
/// The longest wait that is a step of a stroke, and how late one step may be
/// before the next no longer makes up for it.
const LONGEST_STEP: Duration = Duration::from_millis(20);
const MOST_LATE: Duration = Duration::from_millis(5);
/// The time between the points at the end of a stroke that wait for a
/// trailing brush.
const REST: Duration = Duration::from_millis(4);
/// How often Live View is told where the pointer is.
const SHOWN_EVERY: Duration = Duration::from_millis(40);
const MAX_TEXT: usize = 4096;
const MAX_KEY: usize = 32;
/// What a batch is told when its stream ended first.
const CLOSED: &str = "Live View stream closed";

/// One request. DSH waits for its answer without a time limit, so a job that
/// is dropped unanswered, such as one queued while its thread was ending,
/// answers itself.
struct Job {
    id: u64,
    events: Vec<Value>,
    close: bool,
    stop: Stop,
    check: Value,
    /// The chat whose Live View follows the pointer, and what it calls this.
    session: Value,
    act: Value,
    /// The canvas to follow while its strokes are drawn.
    follow: Value,
    /// The windows a drag may drop into besides its own.
    into: Vec<u32>,
    answer: Option<Answer>,
}

type Answer = fn(u64, Result<Value, String>);

impl Job {
    fn answer(mut self, result: Result<Value, String>) {
        if let Some(answer) = self.answer.take() {
            answer(self.id, result);
        }
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        if let Some(answer) = self.answer.take() {
            // A stream that already ended holds nothing: it is closed.
            answer(self.id, if self.close { Ok(json!({})) } else { Err(CLOSED.into()) });
        }
    }
}

/// Who a stream is for and how it delivers. A region is kept in whole
/// points.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Lane {
    pid: i32,
    window: u32,
    agent: bool,
    foreground: bool,
    region: Option<[i64; 4]>,
}

/// The open streams and their threads.
#[derive(Default)]
pub struct Streams {
    open: HashMap<Lane, Sender<Job>>,
    threads: Vec<JoinHandle<()>>,
}

impl Drop for Streams {
    /// Close every stream and wait while each releases what it holds.
    fn drop(&mut self) {
        self.open.clear();
        for thread in self.threads.drain(..) {
            _ = thread.join();
        }
    }
}

impl Streams {
    /// Queue one `stream` request. Called in the order requests arrive, so a
    /// window's batches keep that order. The thread answers.
    pub fn handle(&mut self, id: u64, request: &Value, stop: Stop) {
        let Some(key) = lane(request) else {
            finish(id, Err("invalid Live View stream".into()));
            return;
        };
        let close = request["close"] == true;
        let events = request["events"].as_array().cloned().unwrap_or_default();
        // `open` with no events only opens the stream and reports `buttons`.
        let open_only = request["open"] == true && events.is_empty();
        if !close && !open_only && (events.is_empty() || events.len() > if key.agent { MAX_PACED } else { MAX_EVENTS }) {
            finish(id, Err("invalid Live View stream".into()));
            return;
        }
        if close {
            match self.open.remove(&key) {
                Some(stream) => {
                    // Unsent or unread, the job answers itself.
                    let (check, session, act, follow) = (Value::Null, Value::Null, Value::Null, Value::Null);
                    _ = stream.send(Job { id, events, close, stop, check, session, act, follow, into: Vec::new(), answer: Some(finish) });
                }
                None => finish(id, Ok(json!({}))),
            }
            return;
        }
        let part = |name: &str| request[name].clone();
        let (check, session, act, follow) = (part("check"), part("session"), part("act"), part("follow"));
        let into = request["into"].as_array().into_iter().flatten().filter_map(|id| u32::try_from(id.as_u64()?).ok()).collect();
        let mut job = Job { id, events, close, stop, check, session, act, follow, into, answer: Some(finish) };
        for _ in 0..2 {
            if !self.open.contains_key(&key) {
                self.threads.retain(|thread| !thread.is_finished());
                let (jobs, thread) = open(key);
                self.threads.extend(thread);
                self.open.insert(key, jobs);
            }
            let stream = &self.open[&key];
            match stream.send(job) {
                Ok(()) => return,
                // The stream ended after a failure: open a new one once.
                Err(returned) => {
                    self.open.remove(&key);
                    job = returned.0;
                }
            }
        }
        job.answer(Err(CLOSED.into()));
    }
}

/// The stream a request names: a window, or for foreground input a screen
/// region.
fn lane(request: &Value) -> Option<Lane> {
    let foreground = request["foreground"] == true;
    let region = match request["region"].as_array() {
        None => None,
        Some(region) if foreground && region.len() == 4 => {
            let side = |index: usize| region[index].as_f64().filter(|value| value.is_finite());
            let (x, y, width, height) = (side(0)?, side(1)?, side(2)?, side(3)?);
            (width >= 1.0 && height >= 1.0)
                .then(|| [x.round() as i64, y.round() as i64, width.round() as i64, height.round() as i64])
        }
        Some(_) => return None,
    };
    let pid = request["pid"].as_i64().and_then(|pid| i32::try_from(pid).ok()).filter(|pid| *pid > 0);
    let window = request["window_id"].as_u64().and_then(|id| u32::try_from(id).ok()).filter(|id| *id > 0);
    let (pid, window) = match (region, pid, window) {
        (Some(_), ..) => (0, 0),
        (None, Some(pid), Some(window)) => (pid, window),
        _ => return None,
    };
    Some(Lane { pid, window, agent: request["agent"] == true, foreground, region })
}

fn open(lane: Lane) -> (Sender<Job>, Option<JoinHandle<()>>) {
    let (jobs, queue) = channel();
    let name = format!("dsh-live-stream-{}-{}", lane.pid, lane.window);
    // When no thread starts, the receiver is gone with the closure: sends
    // fail and are answered.
    let thread = std::thread::Builder::new().name(name).spawn(move || run(lane, &queue)).ok();
    (jobs, thread)
}

/// What the person holds down, to release on close.
#[derive(Default)]
struct Held {
    keys: BTreeSet<String>,
    button: Option<(PointerButton, f64, f64)>,
    at: (f64, f64),
    /// The held button was pressed by the pen, which touched like this.
    pen: Option<Pen>,
}

impl Held {
    fn note(&mut self, event: &InteractiveInputEvent) {
        match event {
            InteractiveInputEvent::Key { key, state: KeyState::Down, .. } => {
                self.keys.insert(key.clone());
            }
            InteractiveInputEvent::Key { key, state: KeyState::Up, .. } => {
                self.keys.remove(key);
            }
            InteractiveInputEvent::Pointer { phase, button, x_normalized, y_normalized, pen, .. } => {
                self.at = (*x_normalized, *y_normalized);
                self.pen = *pen;
                match phase {
                    PointerPhase::Down => {
                        self.button = Some((button.unwrap_or(PointerButton::Left), *x_normalized, *y_normalized));
                    }
                    PointerPhase::Up | PointerPhase::Cancel => self.button = None,
                    PointerPhase::Move => {}
                }
            }
            _ => {}
        }
    }

    /// Key and button releases for everything still held.
    fn releases(&mut self) -> Vec<InteractiveInputEvent> {
        let mut events: Vec<_> = std::mem::take(&mut self.keys)
            .into_iter()
            .map(|key| InteractiveInputEvent::Key { key, state: KeyState::Up, modifiers: Vec::new(), repeat: false })
            .collect();
        if let Some((button, ..)) = self.button.take() {
            events.push(InteractiveInputEvent::Pointer {
                phase: PointerPhase::Up,
                button: Some(button),
                x_normalized: self.at.0,
                y_normalized: self.at.1,
                modifiers: Vec::new(),
                pen: self.pen.take().map(|pen| Pen { pressure: 0.0, ..pen }),
            });
        }
        events
    }
}

/// Where the agent's pointer is, for the Live View of its chat.
struct Shown<'a> {
    session: Option<&'a str>,
    act: Option<&'a str>,
    window: u32,
    last: Option<Instant>,
    down: bool,
    /// What a request without an `act` does with the button.
    does: Option<&'static str>,
}

impl<'a> Shown<'a> {
    fn new(lane: Lane, session: &'a Value, act: &'a Value, down: bool) -> Self {
        let session = session.as_str().filter(|_| lane.agent && lane.region.is_none());
        Self { session, act: act.as_str(), window: lane.window, last: None, down, does: None }
    }

    /// What to tell now: each press and lift, and moves every [`SHOWN_EVERY`].
    fn line(&mut self, held: &Held, now: Instant) -> Option<Value> {
        let session = self.session?;
        let before = std::mem::replace(&mut self.down, held.button.is_some());
        self.does = match (before, self.down) {
            (false, true) => Some("click"),
            (true, true) => Some("drag"),
            (true, false) => self.does,
            (false, false) => None,
        };
        if before == self.down && self.last.is_some_and(|last| now < last + SHOWN_EVERY) {
            return None;
        }
        self.last = Some(now);
        let mut pointer = json!({ "window_id": self.window, "x": held.at.0, "y": held.at.1 });
        if let Some(act) = self.act.or(self.does) {
            pointer["action"] = json!(act);
        }
        Some(json!({ "session": session, "pointer": pointer }))
    }
}

fn run(lane: Lane, queue: &Receiver<Job>) {
    // macOS lets a thread of the default class oversleep by a few
    // milliseconds, which is as long as a step of a stroke.
    unsafe { libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_USER_INTERACTIVE, 0) };
    let Ok(first) = queue.recv() else { return };
    let browser_pointer =
        lane.agent && !lane.foreground && platform_macos::input::mouse::chromium_pages(lane.pid);
    let session = InteractiveInputSession::open(InteractiveInputConfig {
        pid: lane.pid,
        window_id: lane.window,
        region: lane.region.map(|[x, y, width, height]| (x as f64, y as f64, width as f64, height as f64)),
        delivery_mode: if lane.foreground {
            InteractiveDeliveryMode::PersistentForeground
        } else {
            InteractiveDeliveryMode::Background
        },
        browser_pointer,
        queue_capacity: 8,
    });
    let session = match session {
        Ok(session) => session,
        Err(error) => {
            // Answer what is queued; the next request opens a new stream.
            first.answer(Err(error.to_string()));
            while let Ok(job) = queue.try_recv() {
                job.answer(Err(error.to_string()));
            }
            return;
        }
    };
    // The real pointer clicks a Chromium page like a person does.
    let buttons = lane.foreground || browser_pointer || !chromium(lane.pid);
    let mut held = Held::default();
    let mut settles = true;
    let mut sequence = 1;
    let mut next = Some(first);
    while let Some(job) = next.take().or_else(|| queue.recv().ok()) {
        if job.close {
            release(&session, &mut held, &mut sequence);
            job.answer(Ok(json!({})));
            return;
        }
        let mut hand = match lane.agent && lane.region.is_none() && !job.follow.is_null() {
            true => Hand::new(lane.pid, lane.window, &job.follow, &job.events),
            false => None,
        };
        // The release of a Command-A that was done without the key.
        let mut skips = false;
        // Holds the application's keys at the stream's window until the answer.
        let mut keys = None;
        let mut readied = false;
        let result = parts(&job.events, lane.agent, buttons).and_then(|parts| {
            let mut guard = |touch: &Touch, sent: usize| match prompt_in_way(lane, touch) {
                Ok(()) => Ok(()),
                Err(why) if sent == 0 => Err(format!("{why}, so nothing was sent")),
                Err(why) => Err(why),
            };
            let down = held.button.is_some();
            let mut shown = Shown::new(lane, &job.session, &job.act, down);
            let mut send = |mut events: Vec<InteractiveInputEvent>| {
                if !job.check.is_null() {
                    let wanted = json!({
                        "windows": job.check["windows"].as_object().into_iter().flatten()
                            .filter_map(|(id, _)| id.parse::<u64>().ok()).collect::<Vec<_>>(),
                        "points": job.check["aim"].as_array().into_iter().flatten()
                            .map(|aim| json!([aim[1], aim[2]])).collect::<Vec<_>>(),
                    });
                    still_aimed(&job.check, &window_info(&wanted))?;
                }
                if lane.agent && !lane.foreground && lane.region.is_none() {
                    if !readied && acts(&events) {
                        readied = true;
                        awake(lane);
                        if settles {
                            match select_window(lane.pid, lane.window) {
                                Ok(scope) => keys = scope,
                                // Not every application tells: it is not asked again.
                                Err(_) => settles = false,
                            }
                        }
                    }
                    events.retain(|event| match all_selected(event) {
                        Some(true) => {
                            skips = platform_macos::ax::select_all::select_all(lane.pid, lane.window);
                            !skips
                        }
                        Some(false) => !std::mem::take(&mut skips),
                        None => true,
                    });
                    if events.is_empty() {
                        return Ok(());
                    }
                }
                for event in &events {
                    held.note(event);
                }
                let points = events.iter().any(|event| matches!(event, InteractiveInputEvent::Pointer { .. }));
                let count = events.len() as u64;
                let batch = InteractiveInputBatch { first_sequence: sequence, events };
                sequence += count;
                session.dispatch(batch).map_err(|error| error.to_string())?;
                if let Some(line) = points.then(|| shown.line(&held, Instant::now())).flatten() {
                    say(&line);
                }
                Ok(())
            };
            let mut long = Long {
                repeats: lane.agent,
                drag: (lane.agent && !lane.foreground && lane.region.is_none()).then(|| Drag::new(lane, browser_pointer, job.into.clone())),
                ..Long::default()
            };
            deliver(parts, down, &job.stop, hand.as_mut(), &mut long, &mut guard, &mut send)
        });
        match result {
            Ok((sent, lost)) => {
                let stopped = job.stop.asked_now();
                if stopped {
                    release(&session, &mut held, &mut sequence);
                }
                if browser_pointer && readied && held.button.is_none() {
                    platform_macos::tools::leave_open_page_session(lane.pid, lane.window);
                }
                let mut answer = json!({ "buttons": buttons, "sent": sent, "stopped": stopped });
                if let Some(hand) = &hand {
                    answer["followed"] = hand.moved(lost);
                    answer["lost"] = json!(lost);
                }
                drop(keys);
                job.answer(Ok(answer));
            }
            Err(error) => {
                release(&session, &mut held, &mut sequence);
                drop(keys);
                job.answer(Err(error));
                // Jobs still queued, also those that arrive while the session
                // shuts down, are dropped with the queue and answer themselves.
                return;
            }
        }
    }
    // The helper is exiting.
    release(&session, &mut held, &mut sequence);
}

/// Whether the windows of a gesture are where they were, and on top where it
/// aims.
fn still_aimed(check: &Value, now: &Value) -> Result<(), String> {
    if now["windows"] != check["windows"] {
        return Err("its windows changed; read them again".into());
    }
    for (index, aim) in check["aim"].as_array().into_iter().flatten().enumerate() {
        if now["top"][index] != aim[0] {
            return Err(format!("another window covers window {} where the gesture goes", aim[0]));
        }
    }
    Ok(())
}

/// Whether a press or a key begins in `events`.
fn acts(events: &[InteractiveInputEvent]) -> bool {
    events.iter().any(|event| match event {
        InteractiveInputEvent::Pointer { phase, .. } => *phase == PointerPhase::Down,
        InteractiveInputEvent::Key { state, .. } => *state == KeyState::Down,
        InteractiveInputEvent::TextCommit { .. } => true,
        _ => false,
    })
}

/// Have an application that is not in front take input for the stream's
/// window. Once it stopped being active, as when the person uses another one,
/// a page in Safari drops every press, and `select_window` cannot tell: Accessibility
/// still names the window as the focused one. A click sends such a press
/// before its own, a stroke must not.
fn awake(lane: Lane) {
    if platform_macos::apps::frontmost_pid() != Some(lane.pid) && !app_counts_itself_active(lane.pid) {
        post_window_key_records(lane.pid, None, lane.window);
    }
}

/// What a request asks of its stream, in order.
enum Part {
    /// Events sent together.
    Events(Vec<InteractiveInputEvent>, Of),
    Wait(Duration),
}

/// What events of a drawing belong to.
#[derive(Clone, Copy)]
struct Of {
    item: Option<u64>,
    /// They are of a stroke, not of a click or key before it.
    line: bool,
}

/// A request's events in batches the driver takes, split at its waits, which
/// only the agent may ask for. Everything is read before anything is sent.
fn parts(values: &[Value], agent: bool, buttons: bool) -> Result<Vec<Part>, String> {
    let mut parts = Vec::new();
    let mut waited = Duration::ZERO;
    let waits = |value: &Value| agent && value["t"] == "wait";
    for run in values.chunk_by(|a, b| !waits(a) && !waits(b)) {
        if waits(&run[0]) {
            let wait = run[0]["ms"].as_u64().map(Duration::from_millis).ok_or("invalid Live View stream")?;
            waited += wait;
            if waited > MAX_WAITS {
                return Err("a gesture may take at most 90 seconds".into());
            }
            parts.push(Part::Wait(wait));
            continue;
        }
        for batch in run.chunks(MAX_EVENTS) {
            parts.push(Part::Events(events(batch, buttons)?, Of { item: batch[0]["n"].as_u64(), line: batch[0]["line"] == true }));
        }
    }
    Ok(parts)
}

/// What events do that a window in front of the target would receive.
#[derive(Default, Debug, PartialEq)]
struct Touch {
    /// Where a button goes down, is held or comes up, or something scrolls
    /// or pinches, as fractions of the target.
    points: Vec<(f64, f64)>,
    /// A key goes down or text is typed.
    types: bool,
    /// A button goes down.
    presses: bool,
    /// The mouse moves by a distance.
    relative: bool,
    /// It does so at the real pointer, before an event put the pointer anywhere.
    from_pointer: bool,
    /// A pointer event gave a position.
    placed: bool,
}

impl Touch {
    /// Add `event`; `down` says whether a button is held, before and after.
    fn add(&mut self, event: &InteractiveInputEvent, down: &mut bool) {
        match event {
            InteractiveInputEvent::Pointer { phase, x_normalized, y_normalized, .. } => {
                self.placed = true;
                let held = std::mem::replace(
                    down,
                    match phase {
                        PointerPhase::Down => true,
                        PointerPhase::Move => *down,
                        PointerPhase::Up | PointerPhase::Cancel => false,
                    },
                );
                self.presses |= *phase == PointerPhase::Down;
                if held || *phase != PointerPhase::Move {
                    self.points.push((*x_normalized, *y_normalized));
                }
            }
            InteractiveInputEvent::RelativeMove { .. } => {
                self.relative = true;
                // While a button is held it goes where that button is.
                self.from_pointer |= !*down && !self.placed;
            }
            InteractiveInputEvent::Scroll { x_normalized, y_normalized, .. }
            | InteractiveInputEvent::Magnify { x_normalized, y_normalized, .. }
            | InteractiveInputEvent::Rotate { x_normalized, y_normalized, .. } => {
                self.points.push((*x_normalized, *y_normalized));
            }
            InteractiveInputEvent::Key { state, .. } => self.types |= *state == KeyState::Down,
            InteractiveInputEvent::TextCommit { .. } => self.types = true,
        }
    }

    fn of<'a>(events: impl IntoIterator<Item = &'a InteractiveInputEvent>, down: &mut bool) -> Self {
        let mut touch = Self::default();
        for event in events {
            touch.add(event, down);
        }
        touch
    }
}

/// Keeps the short steps of a stroke on time: checking and sending a point
/// takes a part of its step, and a thread wakes late.
#[derive(Default)]
struct Pace {
    /// When the current step began.
    began: Option<Instant>,
    /// When it should have, while steps follow one another.
    due: Option<Instant>,
}

impl Pace {
    fn sends(&mut self, now: Instant) {
        self.began = Some(now);
    }

    /// How long `wait` still takes at `now`. A long one holds that long.
    fn left(&mut self, wait: Duration, now: Instant) -> Duration {
        if wait > LONGEST_STEP {
            // A step after it begins where it ends.
            *self = Self::default();
            return wait;
        }
        let began = self.began.unwrap_or(now);
        // Points that catch up arrive at once, and the window drops them.
        let from = self.due.filter(|due| began.saturating_duration_since(*due) < MOST_LATE).unwrap_or(began);
        let due = from + wait;
        self.due = Some(due);
        due.saturating_duration_since(now)
    }
}

/// Send the parts in order until `stop` asks to end; `down` says whether a
/// button is held already. `guard` refuses a touch, told how many events were
/// sent before it: it sees the whole request before anything is sent, then
/// each part again, where `hand` puts it. Returns how many of the events were
/// sent, and whether `hand` has to find the canvas again before the next item.
fn deliver(
    parts: Vec<Part>,
    mut down: bool,
    stop: &Stop,
    mut hand: Option<&mut Hand>,
    long: &mut Long,
    guard: &mut dyn FnMut(&Touch, usize) -> Result<(), String>,
    send: &mut dyn FnMut(Vec<InteractiveInputEvent>) -> Result<(), String>,
) -> Result<(usize, bool), String> {
    let all = parts.iter().flat_map(|part| match part {
        Part::Events(events, _) => events.as_slice(),
        Part::Wait(_) => &[],
    });
    guard(&Touch::of(all, &mut down.clone()), 0)?;
    let mut sent = 0;
    let mut pace = Pace::default();
    let mut last = None;
    let mut parts = VecDeque::from(parts);
    while let Some(part) = parts.pop_front() {
        if long.drag.as_mut().is_some_and(Drag::started) {
            parts.push_front(part);
            sent += drop_there(&mut parts, long, stop, &mut |touch| guard(touch, sent), send)?;
            continue;
        }
        match part {
            Part::Wait(wait) => {
                let left = pace.left(wait, Instant::now());
                match long.wait(left, stop, send)? {
                    // The rest of the wait belongs to the drop.
                    Some(rest) => parts.push_front(Part::Wait(rest)),
                    None => {}
                }
            }
            Part::Events(..) if stop.asked_now() => break,
            Part::Events(mut events, of) => {
                let count = events.len();
                if let Some(hand) = hand.as_deref_mut() {
                    if of.item != last && hand.lost() {
                        return Ok((sent, true));
                    }
                    last = of.item;
                    if !of.line {
                        hand.changed_tool();
                    }
                    for event in events.iter_mut().filter(|_| of.line) {
                        for rest in hand.guide(event) {
                            pace.sends(Instant::now());
                            guard(&Touch::of([&rest], &mut down), sent)?;
                            send(vec![rest])?;
                            _ = stop.wait_blocking(pace.left(REST, Instant::now()));
                        }
                    }
                }
                pace.sends(Instant::now());
                guard(&Touch::of(&events, &mut down), sent)?;
                long.note(&events, of.line, Instant::now());
                send(events)?;
                sent += count;
            }
        }
    }
    Ok((sent, false))
}

/// What goes on while a gesture waits: a key that is down repeats, and a drag
/// may have become a drag-and-drop session.
#[derive(Default)]
struct Long {
    repeats: bool,
    /// The key that is down, its modifiers, and when it repeats next.
    key: Option<(String, Vec<Modifier>, Instant)>,
    drag: Option<Drag>,
}

/// How a key that is held repeats.
const REPEATS_AFTER: Duration = Duration::from_millis(400);
const REPEATS_EVERY: Duration = Duration::from_millis(60);

impl Long {
    fn note(&mut self, events: &[InteractiveInputEvent], line: bool, now: Instant) {
        for event in events {
            match event {
                InteractiveInputEvent::Key { key, state: KeyState::Down, modifiers, .. } if self.repeats && !modifier_key(key) => {
                    self.key = Some((key.clone(), modifiers.clone(), now + REPEATS_AFTER));
                }
                InteractiveInputEvent::Key { key, state: KeyState::Up, .. }
                    if self.key.as_ref().is_some_and(|(held, ..)| held == key) =>
                {
                    self.key = None;
                }
                InteractiveInputEvent::Pointer { phase, .. } if !line => {
                    if let Some(drag) = &mut self.drag {
                        drag.note(*phase, now);
                    }
                }
                _ => {}
            }
        }
    }

    /// Wait `wait`; what is left of it when a drag-and-drop session began.
    fn wait(
        &mut self,
        wait: Duration,
        stop: &Stop,
        send: &mut dyn FnMut(Vec<InteractiveInputEvent>) -> Result<(), String>,
    ) -> Result<Option<Duration>, String> {
        let end = Instant::now() + wait;
        loop {
            let now = Instant::now();
            if let Some((key, modifiers, due)) = self.key.as_mut().filter(|(_, _, due)| *due <= now) {
                *due = now + REPEATS_EVERY;
                send(vec![InteractiveInputEvent::Key {
                    key: key.clone(),
                    state: KeyState::Down,
                    modifiers: modifiers.clone(),
                    repeat: true,
                }])?;
            }
            if self.drag.as_mut().is_some_and(Drag::started) {
                return Ok(Some(end.saturating_duration_since(now)));
            }
            let mut next = end.saturating_duration_since(now);
            if next.is_zero() {
                return Ok(None);
            }
            if let Some((_, _, due)) = &self.key {
                next = next.min(due.saturating_duration_since(now));
            }
            if self.drag.as_ref().is_some_and(|drag| drag.watches(now)) {
                next = next.min(DRAG_LOOKS);
            }
            if !stop.wait_blocking(next) {
                return Ok(None);
            }
        }
    }
}

fn modifier_key(key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    ["command", "cmd", "shift", "option", "alt", "opt", "control", "ctrl", "fn", "meta", "super", "win", "capslock"]
        .iter()
        .any(|name| key.trim_start_matches("right").trim_start_matches('_') == *name)
}

/// Looks for the drag-and-drop session that a background drag may start, such
/// as one of a file or a list's row. macOS ends it by itself soon after,
/// where the last drag event was, as the real button is not down.
struct Drag {
    open: Box<dyn Fn() -> bool>,
    /// Whether another application's window would get a drop at a point.
    covered: Box<dyn Fn(f64, f64) -> bool>,
    /// How long it is held at its end.
    hold: Duration,
    held: bool,
    /// Until when the drag may become one.
    until: Option<Instant>,
    found: bool,
}

const DRAG_STARTS_WITHIN: Duration = Duration::from_millis(1200);
const DRAG_LOOKS: Duration = Duration::from_millis(4);
const DRAG_TICK: Duration = Duration::from_millis(16);
/// Where a session is let go that must not drop: on no screen.
const NOWHERE: (f64, f64) = (-100.0, -100.0);

impl Drag {
    fn new(lane: Lane, page: bool, into: Vec<u32>) -> Self {
        let (pid, window) = (lane.pid, lane.window);
        Self {
            open: Box::new(move || platform_macos::tools::drag_session_open(pid)),
            covered: Box::new(move |x, y| {
                platform_macos::windows::window_bounds_by_id(window).is_some_and(|b| {
                    let (x, y) = (b.x + x * b.width, b.y + y * b.height);
                    platform_macos::windows::covered_by_other_app(pid, window, x, y)
                        && !window_info(&json!({ "points": [[x, y]] }))["top"][0].as_u64().is_some_and(|top| into.contains(&(top as u32)))
                })
            }),
            // A page's session goes on until the release.
            hold: Duration::from_millis(if page { 400 } else { 1500 }),
            held: false,
            until: None,
            found: false,
        }
    }

    fn note(&mut self, phase: PointerPhase, now: Instant) {
        match phase {
            PointerPhase::Down => (self.held, self.until) = (true, None),
            PointerPhase::Move if self.held => _ = self.until.get_or_insert(now + DRAG_STARTS_WITHIN),
            PointerPhase::Move => {}
            PointerPhase::Up | PointerPhase::Cancel => (self.held, self.until) = (false, None),
        }
    }

    fn watches(&self, now: Instant) -> bool {
        self.held && self.until.is_some_and(|until| now < until)
    }

    fn started(&mut self) -> bool {
        self.found = self.found || (self.watches(Instant::now()) && (self.open)());
        self.found
    }
}

/// Take a drag that became a drag-and-drop session to its end at once and hold
/// it there until it is over, leaving out the moves on the way. Returns how
/// many events of `parts` that were; the release stays in there.
fn drop_there(
    parts: &mut VecDeque<Part>,
    long: &mut Long,
    stop: &Stop,
    guard: &mut dyn FnMut(&Touch) -> Result<(), String>,
    send: &mut dyn FnMut(Vec<InteractiveInputEvent>) -> Result<(), String>,
) -> Result<usize, String> {
    let Some(drag) = &mut long.drag else { return Ok(0) };
    (drag.found, drag.until) = (false, None);
    let mut passed = 0;
    let mut end = None;
    let mut keys = Vec::new();
    while let Some(part) = parts.pop_front() {
        let Part::Events(mut events, of) = part else { continue };
        let up = events.iter().position(|event| {
            matches!(event, InteractiveInputEvent::Pointer { phase: PointerPhase::Up | PointerPhase::Cancel, .. })
        });
        let rest = events.split_off(up.unwrap_or(events.len()));
        passed += events.len();
        for event in events.into_iter().chain(rest.first().cloned()) {
            match event {
                InteractiveInputEvent::Pointer { x_normalized, y_normalized, modifiers, .. } => {
                    end = Some((x_normalized, y_normalized, modifiers));
                }
                key @ InteractiveInputEvent::Key { .. } => keys.push(key),
                _ => {}
            }
        }
        if !rest.is_empty() {
            parts.push_front(Part::Events(rest, of));
            break;
        }
    }
    let Some((x, y, modifiers)) = end else { return Ok(passed) };
    let covered = (drag.covered)(x, y);
    let (x, y) = if covered { NOWHERE } else { (x, y) };
    let at = |phase, button| InteractiveInputEvent::Pointer {
        phase,
        button,
        x_normalized: x,
        y_normalized: y,
        modifiers: modifiers.clone(),
        pen: None,
    };
    if !covered {
        guard(&Touch::of([&at(PointerPhase::Move, None)], &mut true))?;
    }
    if !keys.is_empty() {
        send(keys)?;
    }
    let deadline = Instant::now() + drag.hold;
    while Instant::now() < deadline {
        send(vec![at(PointerPhase::Move, None)])?;
        if !stop.wait_blocking(DRAG_TICK) || !(drag.open)() {
            break;
        }
    }
    if covered {
        send(vec![at(PointerPhase::Up, None)])?;
        return Err("another application's window covers the place of the drop and would have got it, so nothing was dropped. Park the window, or use a menu command or cut and paste.".into());
    }
    Ok(passed)
}

/// Refuse what would reach a system security or consent prompt. Real input
/// goes to whatever is on top or in front, not to the window it was aimed
/// at; the agent's background input goes to its process.
fn prompt_in_way(lane: Lane, touch: &Touch) -> Result<(), String> {
    use platform_macos::security_prompt::{refuse_frontmost_keys, refuse_pid, refuse_points};
    const REFUSE: cua_driver_core::security_prompt::PromptInput = cua_driver_core::security_prompt::PromptInput::Refuse;
    if touch.points.is_empty() && !touch.types && !touch.relative {
        return Ok(());
    }
    if !lane.foreground {
        return match lane.agent && refuse_pid(REFUSE, lane.pid).is_err() {
            true => Err("this window is a system security or consent prompt: the person answers it".into()),
            false => Ok(()),
        };
    }
    if touch.types || touch.presses {
        refuse_frontmost_keys(REFUSE)
            .map_err(|_| "a password or permission prompt is in front: the person answers it")?;
    }
    let at_pointer = match touch.from_pointer {
        true => Some(pointer_over(lane)?),
        false => None,
    };
    if touch.points.is_empty() && at_pointer.is_none() {
        return Ok(());
    }
    let [x, y, width, height] = match lane.region {
        Some(region) => region.map(|side| side as f64),
        None => platform_macos::windows::window_bounds_by_id(lane.window)
            .map(|b| [b.x, b.y, b.width, b.height])
            .ok_or("its window is gone")?,
    };
    let mut points: Vec<_> = touch.points.iter().map(|(fx, fy)| (x + fx * width, y + fy * height)).collect();
    points.extend(at_pointer);
    refuse_points(REFUSE, &points).map_err(|prompt| {
        let owner = prompt.owner;
        format!("another window, a system security or consent prompt ({owner}), is in front there: the person answers it")
    })
}

/// Where the real pointer is, refused unless the stream's window is on top
/// there: a relative move would reach whatever else is under it.
fn pointer_over(lane: Lane) -> Result<(f64, f64), String> {
    let at = platform_macos::input::interactive::pointer_location().ok_or("the pointer cannot be read")?;
    let over = match lane.region {
        Some(region) => {
            let [x, y, width, height] = region.map(|side| side as f64);
            (x..x + width).contains(&at.0) && (y..y + height).contains(&at.1)
        }
        None => window_info(&json!({ "windows": [lane.window], "points": [[at.0, at.1]] }))["top"][0] == lane.window,
    };
    over.then_some(at).ok_or_else(|| {
        "the pointer is not over this window (put a move event before move_by to place it)".into()
    })
}

fn release(session: &InteractiveInputSession, held: &mut Held, sequence: &mut u64) {
    let events = held.releases();
    if events.is_empty() {
        return;
    }
    let count = events.len() as u64;
    _ = session.dispatch(InteractiveInputBatch { first_sequence: *sequence, events });
    *sequence += count;
}

/// Whether `event` presses (`true`) or releases Command-A, which selects
/// nothing in an application that is not in front.
fn all_selected(event: &InteractiveInputEvent) -> Option<bool> {
    match event {
        InteractiveInputEvent::Key { key, state, modifiers, .. }
            if key.eq_ignore_ascii_case("a") && modifiers.as_slice() == [Modifier::Command] =>
        {
            Some(*state == KeyState::Down)
        }
        _ => None,
    }
}

/// Whether the application is built on Chromium, such as Chrome, Edge,
/// Brave, Arc or an Electron application.
fn chromium(pid: i32) -> bool {
    if platform_macos::ax::enablement::chromium_web_process(pid) {
        return true;
    }
    let Some(bundle) = platform_macos::apps::bundle_path_for_pid(pid) else { return false };
    chromium_frameworks(&bundle.join("Contents/Frameworks"))
}

fn chromium_frameworks(frameworks: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(frameworks) else { return false };
    entries.filter_map(Result::ok).any(|entry| {
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        name.contains("chromium")
            || name.starts_with("electron framework")
            || name.starts_with("arccore")
            || (name.ends_with(" framework.framework")
                && ["chrome", "edge", "brave", "vivaldi", "opera"].iter().any(|brand| name.contains(brand)))
    })
}

fn modifiers(value: &Value) -> Result<Vec<Modifier>, String> {
    let Some(names) = value.as_array() else { return Ok(Vec::new()) };
    if names.len() > 5 {
        return Err("invalid Live View stream".into());
    }
    names
        .iter()
        .map(|name| match name.as_str() {
            Some("command") => Ok(Modifier::Command),
            Some("shift") => Ok(Modifier::Shift),
            Some("option") => Ok(Modifier::Option),
            Some("control") => Ok(Modifier::Control),
            Some("function") => Ok(Modifier::Function),
            _ => Err("invalid Live View stream".into()),
        })
        .collect()
}

fn phase(value: &Value) -> Result<GesturePhase, String> {
    match value.as_str().unwrap_or("none") {
        "none" => Ok(GesturePhase::None),
        "may_begin" => Ok(GesturePhase::MayBegin),
        "began" => Ok(GesturePhase::Began),
        "changed" => Ok(GesturePhase::Changed),
        "ended" => Ok(GesturePhase::Ended),
        "cancelled" => Ok(GesturePhase::Cancelled),
        _ => Err("invalid Live View stream".into()),
    }
}

fn button(value: &Value) -> Result<Option<PointerButton>, String> {
    match value.as_str() {
        None => Ok(None),
        Some("left") => Ok(Some(PointerButton::Left)),
        Some("right") => Ok(Some(PointerButton::Right)),
        Some("middle") => Ok(Some(PointerButton::Middle)),
        Some("back") => Ok(Some(PointerButton::Back)),
        Some("forward") => Ok(Some(PointerButton::Forward)),
        Some(_) => Err("invalid Live View stream".into()),
    }
}

/// The pen of a pointer event: its pressure `p`, how far it leans `lean` and
/// the turn of its barrel `turn`, and whether its `eraser` is down. `Some(None)`
/// is a mouse.
fn pen(value: &Value) -> Option<Option<Pen>> {
    if value["p"].is_null() {
        return Some(None);
    }
    let part = |value: &Value, most: f64| match value {
        Value::Null => Some(0.0),
        value => value.as_f64().filter(|part| part.abs() <= most),
    };
    Some(Some(Pen {
        pressure: value["p"].as_f64().filter(|p| (0.0..=1.0).contains(p))?,
        tilt: (part(&value["lean"][0], 1.0)?, part(&value["lean"][1], 1.0)?),
        rotation: part(&value["turn"], 360.0)?,
        eraser: value["eraser"] == true,
    }))
}

/// The driver events for DSH's stream events. Coordinates are fractions of
/// the window; only a drag may leave it.
fn events(values: &[Value], buttons: bool) -> Result<Vec<InteractiveInputEvent>, String> {
    let invalid = || "invalid Live View stream".to_owned();
    values
        .iter()
        .map(|value| {
            let point = || -> Result<(f64, f64), String> {
                Ok((value["x"].as_f64().ok_or_else(invalid)?, value["y"].as_f64().ok_or_else(invalid)?))
            };
            Ok(match value["t"].as_str().ok_or_else(invalid)? {
                kind @ ("move" | "down" | "up") => {
                    let (x, y) = point()?;
                    let phase = match kind {
                        "move" => PointerPhase::Move,
                        "down" => PointerPhase::Down,
                        _ => PointerPhase::Up,
                    };
                    if phase != PointerPhase::Move && !buttons {
                        return Err("buttons_unavailable".into());
                    }
                    InteractiveInputEvent::Pointer {
                        phase,
                        button: button(&value["b"])?,
                        x_normalized: x,
                        y_normalized: y,
                        modifiers: modifiers(&value["m"])?,
                        pen: pen(value).ok_or_else(invalid)?,
                    }
                }
                "by" => {
                    let delta = |key: &str| {
                        value[key].as_i64().and_then(|delta| i32::try_from(delta).ok()).ok_or_else(invalid)
                    };
                    InteractiveInputEvent::RelativeMove {
                        delta_x: delta("dx")?,
                        delta_y: delta("dy")?,
                        modifiers: modifiers(&value["m"])?,
                    }
                }
                "scroll" => {
                    let (x, y) = point()?;
                    InteractiveInputEvent::Scroll {
                        x_normalized: x,
                        y_normalized: y,
                        delta_x: value["dx"].as_f64().unwrap_or(0.0).clamp(-2000.0, 2000.0),
                        delta_y: value["dy"].as_f64().unwrap_or(0.0).clamp(-2000.0, 2000.0),
                        phase: phase(&value["phase"])?,
                        momentum_phase: phase(&value["momentum"])?,
                        precise: value["precise"] == true,
                        modifiers: modifiers(&value["m"])?,
                    }
                }
                kind @ ("magnify" | "rotate") => {
                    let (x, y) = point()?;
                    let (phase, modifiers) = (phase(&value["phase"])?, modifiers(&value["m"])?);
                    if kind == "magnify" {
                        let amount = value["amount"].as_f64().filter(|amount| amount.abs() <= 5.0);
                        InteractiveInputEvent::Magnify {
                            x_normalized: x,
                            y_normalized: y,
                            amount: amount.ok_or_else(invalid)?,
                            phase,
                            modifiers,
                        }
                    } else {
                        let degrees = value["degrees"].as_f64().filter(|degrees| degrees.abs() <= 360.0);
                        InteractiveInputEvent::Rotate {
                            x_normalized: x,
                            y_normalized: y,
                            degrees: degrees.ok_or_else(invalid)?,
                            phase,
                            modifiers,
                        }
                    }
                }
                "key" => {
                    let key = value["key"].as_str().filter(|key| !key.is_empty() && key.len() <= MAX_KEY);
                    InteractiveInputEvent::Key {
                        key: key.ok_or_else(invalid)?.to_owned(),
                        state: if value["down"] == true { KeyState::Down } else { KeyState::Up },
                        modifiers: modifiers(&value["m"])?,
                        repeat: value["repeat"] == true,
                    }
                }
                "text" => {
                    let text = value["text"].as_str().filter(|text| !text.is_empty() && text.len() <= MAX_TEXT);
                    InteractiveInputEvent::TextCommit { text: text.ok_or_else(invalid)?.to_owned() }
                }
                _ => return Err(invalid()),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stream_events_become_driver_events_and_chromium_gets_no_presses() {
        let batch = [
            json!({ "t": "move", "x": 0.5, "y": 0.5 }),
            json!({ "t": "scroll", "x": 0.5, "y": 0.5, "dy": 12.5, "phase": "changed", "precise": true, "m": ["control"] }),
            json!({ "t": "key", "key": "a", "down": true, "m": ["shift"] }),
            json!({ "t": "text", "text": "é" }),
        ];
        let parsed = events(&batch, false).unwrap();
        assert_eq!(parsed.len(), 4);
        assert!(matches!(
            &parsed[1],
            InteractiveInputEvent::Scroll { precise: true, phase: GesturePhase::Changed, modifiers, .. }
                if modifiers == &[Modifier::Control]
        ));
        let press = [json!({ "t": "down", "x": 0.5, "y": 0.5, "b": "middle" })];
        assert_eq!(events(&press, false).unwrap_err(), "buttons_unavailable");
        assert!(events(&press, true).is_ok());
        assert!(events(&[json!({ "t": "key", "key": "", "down": true })], true).is_err());
        let selects = |event: Value| all_selected(&events(&[event], true).unwrap()[0]);
        let key = |key: &str, down: bool, held: Value| json!({ "t": "key", "key": key, "down": down, "m": held });
        assert_eq!(selects(key("a", true, json!(["command"]))), Some(true));
        assert_eq!(selects(key("a", false, json!(["command"]))), Some(false));
        assert_eq!(selects(key("a", true, json!(["command", "shift"]))), None);
        assert_eq!(selects(key("a", true, json!([]))), None);
        let starts = |event: Value| acts(&events(&[event], true).unwrap());
        assert!(starts(key("a", true, json!([]))) && starts(json!({ "t": "text", "text": "é" })));
        assert!(starts(json!({ "t": "down", "x": 0.5, "y": 0.5 })) && !starts(json!({ "t": "up", "x": 0.5, "y": 0.5 })));
        assert!(!starts(key("a", false, json!([]))) && !starts(batch[0].clone()) && !starts(batch[1].clone()));
        assert!(events(&[json!({ "t": "move", "x": 0.5, "y": 0.5, "m": ["hyper"] })], true).is_err());
        let pinch = [
            json!({ "t": "magnify", "x": 0.5, "y": 0.5, "amount": 0.2, "phase": "began" }),
            json!({ "t": "rotate", "x": 0.5, "y": 0.5, "degrees": -15, "phase": "changed", "m": ["option"] }),
        ];
        let parsed = events(&pinch, false).unwrap();
        assert!(
            matches!(parsed[0], InteractiveInputEvent::Magnify { amount, phase: GesturePhase::Began, .. } if amount == 0.2)
        );
        assert!(matches!(parsed[1], InteractiveInputEvent::Rotate { degrees, .. } if degrees == -15.0));
        assert!(events(&[json!({ "t": "magnify", "x": 0.5, "y": 0.5, "amount": 9 })], true).is_err());
    }

    #[test]
    fn a_stream_is_the_person_s_or_the_agent_s_and_a_region_needs_the_real_pointer() {
        let person = lane(&json!({ "pid": 7, "window_id": 70 })).unwrap();
        let agent = lane(&json!({ "pid": 7, "window_id": 70, "agent": true })).unwrap();
        assert!(person != agent && !person.foreground && agent.agent);
        let across = lane(&json!({ "foreground": true, "agent": true, "region": [0, 25.4, 1440, 875] })).unwrap();
        assert_eq!((across.pid, across.window, across.region), (0, 0, Some([0, 25, 1440, 875])));
        assert!(lane(&json!({ "agent": true, "region": [0, 0, 100, 100] })).is_none());
        assert!(lane(&json!({ "foreground": true, "region": [0, 0, 0, 100] })).is_none());
        assert!(lane(&json!({ "pid": 7 })).is_none());
    }

    #[test]
    fn a_request_queued_while_its_stream_ends_is_still_answered() {
        static ANSWERS: std::sync::Mutex<Vec<(u64, Result<Value, String>)>> = std::sync::Mutex::new(Vec::new());
        let job = |id, close| Job {
            id,
            events: Vec::new(),
            close,
            stop: Stop::default(),
            check: Value::Null,
            session: Value::Null,
            act: Value::Null,
            follow: Value::Null,
            into: Vec::new(),
            answer: Some(|id, result| ANSWERS.lock().unwrap().push((id, result))),
        };
        let (jobs, queue) = channel();
        jobs.send(job(1, false)).unwrap();
        // The thread reads one batch, answers it and ends.
        queue.recv().unwrap().answer(Err("buttons_unavailable".into()));
        // DSH's next requests arrive before the queue is gone.
        jobs.send(job(2, true)).unwrap();
        jobs.send(job(3, false)).unwrap();
        drop(queue);
        // One that arrives later comes back unsent, to open a new stream.
        drop(jobs.send(job(4, true)));
        let refused = |text: &str| Err::<Value, _>(text.to_owned());
        assert_eq!(
            *ANSWERS.lock().unwrap(),
            [(1, refused("buttons_unavailable")), (2, Ok(json!({}))), (3, refused(CLOSED)), (4, Ok(json!({})))]
        );
    }

    #[test]
    fn live_view_hears_where_the_agent_s_pointer_is_while_it_draws() {
        let lane = lane(&json!({ "pid": 7, "window_id": 70, "agent": true })).unwrap();
        let (session, act) = (json!("a"), json!("draw"));
        let mut shown = Shown::new(lane, &session, &act, false);
        let start = Instant::now();
        let mut held = Held { button: Some((PointerButton::Left, 0.2, 0.3)), at: (0.2, 0.3), ..Held::default() };
        assert_eq!(
            shown.line(&held, start),
            Some(json!({ "session": "a", "pointer": { "window_id": 70, "x": 0.2, "y": 0.3, "action": "draw" } }))
        );
        // Not every point of a stroke, but always where it ends.
        assert_eq!(shown.line(&held, start + SHOWN_EVERY / 2), None);
        assert!(shown.line(&held, start + SHOWN_EVERY).is_some());
        held.button = None;
        assert!(shown.line(&held, start + SHOWN_EVERY).is_some());
        // On the way to the next stroke too, not every point.
        assert_eq!(shown.line(&held, start + SHOWN_EVERY + SHOWN_EVERY / 2), None);
        // A gesture clicks until it moves with the button held.
        let mut gesture = Shown::new(lane, &session, &Value::Null, false);
        let mut does = |held: &Held, after: u32| {
            gesture.line(held, start + SHOWN_EVERY * after).unwrap()["pointer"]["action"].clone()
        };
        assert_eq!(does(&held, 0), Value::Null);
        held.button = Some((PointerButton::Left, 0.2, 0.3));
        assert_eq!(does(&held, 1), "click");
        assert_eq!(does(&held, 2), "drag");
        held.button = None;
        assert_eq!(does(&held, 3), "drag");
        assert_eq!(does(&held, 4), Value::Null);
        // The person's own input is not reported.
        let person = Lane { agent: false, ..lane };
        assert_eq!(Shown::new(person, &session, &act, false).line(&held, start), None);
    }

    #[test]
    fn a_paced_request_keeps_its_order_and_waits_and_only_the_agent_paces() {
        let values: Vec<Value> = [
            json!({ "t": "down", "x": 0.1, "y": 0.1 }),
            json!({ "t": "wait", "ms": 30 }),
            json!({ "t": "wait", "ms": 10 }),
        ]
        .into_iter()
        .chain((0..200).map(|n| json!({ "t": "move", "x": f64::from(n) / 200.0, "y": 0.1 })))
        .collect();
        let mut batches = Vec::new();
        let started = std::time::Instant::now();
        let sent = deliver(parts(&values, true, true).unwrap(), false, &Stop::default(), None, &mut Long::default(), &mut |_, _| Ok(()), &mut |events| {
            batches.push((events.len(), started.elapsed()));
            Ok(())
        });
        assert_eq!(sent, Ok((201, false)));
        assert_eq!(batches.iter().map(|(count, _)| *count).collect::<Vec<_>>(), [1, MAX_EVENTS, 72]);
        assert!(batches[1].1 >= Duration::from_millis(40), "{batches:?}");
        assert!(parts(&values, false, true).is_err());
        // A mistake late in the list is found before anything is sent.
        let mut late = values.clone();
        late.push(json!({ "t": "move" }));
        assert!(parts(&late, true, true).is_err());
        assert!(parts(&vec![json!({ "t": "wait", "ms": 60_000 }); 2], true, true).is_err());
    }

    #[test]
    fn a_gesture_across_windows_ends_when_one_moves_or_is_covered() {
        let place = |x: f64| json!({ "80": { "pid": 9, "app": "A", "bounds": [x, 0.0, 9.0, 9.0] } });
        let check = json!({ "windows": place(1.0), "aim": [[80, 5.0, 5.0], [81, 6.0, 6.0]] });
        let now = |x: f64, top: Value| json!({ "windows": place(x), "top": top });
        assert_eq!(still_aimed(&check, &now(1.0, json!([80, 81]))), Ok(()));
        assert!(still_aimed(&check, &now(2.0, json!([80, 81]))).unwrap_err().contains("changed"));
        assert!(still_aimed(&check, &now(1.0, json!([80, 5]))).unwrap_err().contains("covers window 81"));
        assert!(still_aimed(&check, &now(1.0, json!([null, 81]))).is_err());
    }

    #[test]
    fn a_stop_between_events_sends_no_more_and_says_how_many_were_sent() {
        let values: Vec<Value> = (0..50)
            .flat_map(|_| [json!({ "t": "move", "x": 0.5, "y": 0.5 }), json!({ "t": "wait", "ms": 1500 })])
            .collect();
        let stop = Stop::default();
        let mut count = 0;
        let started = std::time::Instant::now();
        let sent = deliver(parts(&values, true, true).unwrap(), false, &stop, None, &mut Long::default(), &mut |_, _| Ok(()), &mut |_| {
            count += 1;
            stop.now();
            Ok(())
        });
        assert_eq!((sent, count), (Ok((1, false)), 1));
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    /// A prompt over (0.4..0.6, 0.4..0.6): `guard` as the thread uses it.
    fn sent_past_a_prompt(values: &[Value], down: bool, appears_after: usize) -> (Result<usize, String>, usize) {
        let mut count = 0;
        let covered = |at: &(f64, f64)| (0.4..0.6).contains(&at.0) && (0.4..0.6).contains(&at.1);
        let result = deliver(
            parts(values, true, true).unwrap(),
            down,
            &Stop::default(),
            None,
            &mut Long::default(),
            &mut |touch, sent| match sent >= appears_after && touch.points.iter().any(covered) {
                true => Err("prompt".into()),
                false => Ok(()),
            },
            &mut |events| {
                count += events.len();
                Ok(())
            },
        );
        (result.map(|(sent, _)| sent), count)
    }

    #[test]
    fn a_prompt_anywhere_a_button_is_down_ends_a_gesture_before_it_starts() {
        let at = |kind: &str, x: f64| json!({ "t": kind, "x": x, "y": x });
        let wait = json!({ "t": "wait", "ms": 1 });
        let refused = (Err("prompt".to_owned()), 0);
        // Pressed on it, dragged across it, released on it.
        for path in [[0.5, 0.7, 0.8], [0.1, 0.5, 0.8], [0.1, 0.2, 0.5]] {
            let gesture = [at("down", path[0]), wait.clone(), at("move", path[1]), wait.clone(), at("up", path[2])];
            assert_eq!(sent_past_a_prompt(&gesture, false, 0), refused, "{path:?}");
        }
        assert_eq!(sent_past_a_prompt(&[at("move", 0.5)], true, 0), refused);
        assert_eq!(sent_past_a_prompt(&[at("scroll", 0.5)], false, 0), refused);
        // Moving over it without a button does nothing to it.
        assert_eq!(sent_past_a_prompt(&[at("move", 0.5)], false, 0), (Ok(1), 1));
        assert_eq!(sent_past_a_prompt(&[at("down", 0.1), at("up", 0.1), at("move", 0.5)], false, 0), (Ok(3), 3));
    }

    #[test]
    fn a_prompt_that_appears_during_a_gesture_ends_it_before_the_next_part() {
        let at = |kind: &str, x: f64| json!({ "t": kind, "x": x, "y": x });
        let wait = json!({ "t": "wait", "ms": 1 });
        let gesture = [at("down", 0.1), wait.clone(), at("move", 0.5), wait, at("up", 0.8)];
        assert_eq!(sent_past_a_prompt(&gesture, false, 1), (Err("prompt".into()), 1));
    }

    #[test]
    fn what_a_gesture_types_and_presses_is_known_before_it_is_sent() {
        let touch = |values: &[Value]| Touch::of(&events(values, true).unwrap(), &mut false);
        let up = touch(&[json!({ "t": "key", "key": "a", "down": false })]);
        assert_eq!(up, Touch::default());
        assert!(touch(&[json!({ "t": "key", "key": "a", "down": true })]).types);
        assert!(touch(&[json!({ "t": "text", "text": "a" })]).types);
        assert!(touch(&[json!({ "t": "down", "x": 0.1, "y": 0.1 })]).presses);
    }

    #[test]
    fn a_pen_event_carries_its_pressure_lean_and_turn() {
        let read = |value: Value| match events(&[value], true)?.remove(0) {
            InteractiveInputEvent::Pointer { pen, .. } => Ok(pen),
            other => Err(format!("{other:?}")),
        };
        assert_eq!(read(json!({ "t": "move", "x": 0.5, "y": 0.5 })), Ok(None));
        assert_eq!(read(json!({ "t": "move", "x": 0.5, "y": 0.5, "p": 0.25 })), Ok(Some(Pen::pressing(0.25))));
        assert_eq!(
            read(json!({ "t": "down", "x": 0.5, "y": 0.5, "p": 1, "lean": [-0.5, 1], "turn": 90 })),
            Ok(Some(Pen { pressure: 1.0, tilt: (-0.5, 1.0), rotation: 90.0, eraser: false }))
        );
        for wrong in [json!({ "p": 2 }), json!({ "p": "hard" }), json!({ "p": 1, "lean": [2, 0] }), json!({ "p": 1, "turn": 400 })] {
            let mut event = json!({ "t": "move", "x": 0.5, "y": 0.5 });
            event.as_object_mut().unwrap().extend(wrong.as_object().unwrap().clone());
            assert!(read(event).is_err(), "{wrong}");
        }
    }

    #[test]
    fn steps_of_a_stroke_stay_on_time_and_long_waits_hold() {
        let ms = Duration::from_millis;
        let start = Instant::now();
        let mut pace = Pace::default();
        pace.sends(start);
        // Sending took 3 ms of the step.
        assert_eq!(pace.left(ms(8), start + ms(3)), ms(5));
        // The thread woke 2 ms late: the next step is that much shorter.
        pace.sends(start + ms(10));
        assert_eq!(pace.left(ms(8), start + ms(10)), ms(6));
        // Far behind, it starts anew rather than sending points at once.
        pace.sends(start + ms(100));
        assert_eq!(pace.left(ms(8), start + ms(101)), ms(7));
        assert_eq!(pace.left(ms(300), start + ms(150)), ms(300));
        assert_eq!(pace.left(ms(10), start + ms(450)), ms(10));
        assert_eq!(pace.left(ms(10), start + ms(460)), ms(10));
        pace.sends(start + ms(470));
        assert_eq!(pace.left(ms(8), start + ms(470)), ms(8));
    }

    #[test]
    fn a_relative_move_is_read_and_says_whether_it_starts_at_the_pointer() {
        let by = json!({ "t": "by", "dx": 30, "dy": -4 });
        let parsed = events(std::slice::from_ref(&by), false).unwrap();
        assert!(matches!(parsed[0], InteractiveInputEvent::RelativeMove { delta_x: 30, delta_y: -4, .. }));
        assert!(events(&[json!({ "t": "by", "dx": 0.5, "dy": 0 })], true).is_err());
        let touch = |values: &[Value]| Touch::of(&events(values, true).unwrap(), &mut false);
        let alone = touch(std::slice::from_ref(&by));
        assert!(alone.relative && alone.from_pointer && alone.points.is_empty());
        let placed = touch(&[json!({ "t": "move", "x": 0.5, "y": 0.5 }), by.clone()]);
        assert!(placed.relative && !placed.from_pointer);
        let held = touch(&[json!({ "t": "down", "x": 0.5, "y": 0.5 }), by]);
        assert!(!held.from_pointer && held.points == [(0.5, 0.5)]);
    }

    #[test]
    fn everything_held_is_released_once() {
        let mut held = Held::default();
        for event in events(
            &[
                json!({ "t": "key", "key": "shift", "down": true }),
                json!({ "t": "key", "key": "a", "down": true }),
                json!({ "t": "key", "key": "a", "down": false }),
                json!({ "t": "down", "x": 0.2, "y": 0.3, "b": "middle" }),
                json!({ "t": "move", "x": 0.4, "y": 0.6 }),
            ],
            true,
        )
        .unwrap()
        {
            held.note(&event);
        }
        let releases = held.releases();
        assert_eq!(releases.len(), 2);
        assert!(matches!(&releases[0], InteractiveInputEvent::Key { key, state: KeyState::Up, .. } if key == "shift"));
        assert!(matches!(
            releases[1],
            InteractiveInputEvent::Pointer { phase: PointerPhase::Up, button: Some(PointerButton::Middle), x_normalized, .. }
                if x_normalized == 0.4
        ));
        assert!(held.releases().is_empty());
    }

    #[test]
    fn chromium_and_electron_bundles_are_recognized_by_their_frameworks() {
        let root = std::env::temp_dir().join(format!("dsh-stream-test-{}", std::process::id()));
        for (name, chromium) in [
            ("Google Chrome Framework.framework", true),
            ("Electron Framework.framework", true),
            ("Sparkle.framework", false),
        ] {
            let frameworks = root.join(name.replace(' ', "-")).join("Frameworks");
            std::fs::create_dir_all(frameworks.join(name)).unwrap();
            assert_eq!(chromium_frameworks(&frameworks), chromium, "{name}");
        }
        _ = std::fs::remove_dir_all(root);
    }

    /// What `values` send when a session opens with the third move and ends
    /// two looks later, or never.
    fn sent_with_a_session(values: &[Value], covered: bool) -> (Result<(usize, bool), String>, Vec<InteractiveInputEvent>) {
        use std::cell::Cell;
        use std::rc::Rc;
        let (moves, looks) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
        let (seen, looked) = (moves.clone(), looks.clone());
        let mut long = Long {
            drag: Some(Drag {
                open: Box::new(move || {
                    looked.set(looked.get() + u32::from(seen.get() >= 3));
                    (1..4).contains(&looked.get())
                }),
                covered: Box::new(move |_, _| covered),
                hold: Duration::from_millis(500),
                held: false,
                until: None,
                found: false,
            }),
            ..Long::default()
        };
        let mut sent = Vec::new();
        let result = deliver(parts(values, true, true).unwrap(), false, &Stop::default(), None, &mut long, &mut |_, _| Ok(()), &mut |events| {
            moves.set(moves.get() + events.iter().filter(|event| matches!(event, InteractiveInputEvent::Pointer { phase: PointerPhase::Move, .. })).count());
            sent.extend(events);
            Ok(())
        });
        (result, sent)
    }

    #[test]
    fn a_drag_that_became_a_session_goes_to_its_end_at_once() {
        let mut values = vec![json!({ "t": "down", "x": 0.1, "y": 0.1 })];
        for step in 1..=40 {
            values.extend([json!({ "t": "wait", "ms": 5 }), json!({ "t": "move", "x": 0.1 + 0.02 * f64::from(step), "y": 0.1 })]);
        }
        values.extend([json!({ "t": "wait", "ms": 200 }), json!({ "t": "up", "x": 0.9, "y": 0.1 }), json!({ "t": "key", "key": "a", "down": true })]);
        let places = |sent: &[InteractiveInputEvent]| -> Vec<f64> {
            sent.iter().filter_map(|event| match event {
                InteractiveInputEvent::Pointer { x_normalized, .. } => Some(*x_normalized),
                _ => None,
            }).collect()
        };
        let (result, sent) = sent_with_a_session(&values, false);
        assert_eq!(result, Ok((43, false)));
        let at = places(&sent);
        assert!(at.len() < 12 && at[3] < 0.2 && at[4..].iter().all(|x| *x == 0.9), "{at:?}");
        assert!(matches!(sent.last(), Some(InteractiveInputEvent::Key { .. })));
        // Where another application would get it, it is let go on no screen.
        let (result, sent) = sent_with_a_session(&values, true);
        assert!(result.unwrap_err().contains("nothing was dropped"));
        let at = places(&sent);
        assert!(!at.contains(&0.9) && at.last() == Some(&NOWHERE.0), "{at:?}");
        assert!(matches!(sent.last(), Some(InteractiveInputEvent::Pointer { phase: PointerPhase::Up, .. })));
    }

    #[test]
    fn a_held_key_repeats_until_it_comes_up_and_a_modifier_does_not() {
        let held = |key: &str| {
            let values = [json!({ "t": "key", "key": key, "down": true }), json!({ "t": "wait", "ms": 600 }), json!({ "t": "key", "key": key, "down": false }), json!({ "t": "wait", "ms": 200 })];
            let mut long = Long { repeats: true, ..Long::default() };
            let mut repeats = 0;
            deliver(parts(&values, true, true).unwrap(), false, &Stop::default(), None, &mut long, &mut |_, _| Ok(()), &mut |events| {
                repeats += events.iter().filter(|event| matches!(event, InteractiveInputEvent::Key { repeat: true, .. })).count();
                Ok(())
            }).unwrap();
            repeats
        };
        assert!((2..=4).contains(&held("w")));
        assert_eq!((held("shift"), held("right_option")), (0, 0));
    }
}
