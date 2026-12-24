//! Process-local bridge for the embedded native client. No commands are
//! exposed as model tools, plugin APIs or network endpoints. This registry
//! never holds frames or starts a capture. The viewer owns that lifetime.
use super::*;
use crate::grants::{Foreground, Grants};
use dsh_core_agent::CancelCause;
use std::collections::HashMap;
use std::sync::{
    LazyLock, OnceLock, Weak,
    atomic::{AtomicBool, AtomicU64, AtomicUsize},
};
use std::time::{Duration, Instant};
use tokio::sync::{mpsc, oneshot, watch};

mod events;
pub use events::{Button, Input, Phase, Pointer, Raw, Target};

static CHATS: LazyLock<Mutex<HashMap<String, Chat>>> = LazyLock::new(Mutex::default);
/// Chats the person gave full control, with when each last used it. Kept
/// apart from [`Chat`], which a new turn replaces. Locked after `CHATS`,
/// never before it.
static FULL: LazyLock<Mutex<HashMap<String, Instant>>> = LazyLock::new(Mutex::default);

/// Whether the person gave `session` full control and it has not lapsed.
pub(crate) fn full_control(session: &str) -> bool {
    let now = Instant::now();
    let mut full = FULL.lock().unwrap();
    full.retain(|_, used| now < *used + crate::grants::FULL_IDLE);
    full.contains_key(session)
}

/// End full control of the picked chats.
fn end_full(pick: impl Fn(&str) -> bool) {
    FULL.lock().unwrap().retain(|session, _| !pick(session));
}

/// End full control of `session`, for a Stop that cancels the turn without
/// going through this module.
pub fn end_full_control(session: &str) {
    let mut chats = CHATS.lock().unwrap();
    if let Some(chat) = chats.get_mut(session) {
        chat.input_generation = generation();
    }
    end_full(|id| id == session);
    drop(chats);
    armed_changed();
}
static NEXT: AtomicU64 = AtomicU64::new(1);
fn generation() -> u64 {
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// Largest frame edge, in pixels, the viewer may bind manual input to.
pub const MAX_FRAME_EDGE: u32 = 4096;

/// Add `next` to a batch, merging it into a move or scroll it continues.
fn coalesce(batch: &mut Vec<Raw>, next: Raw) {
    match (batch.last_mut(), next) {
        (
            Some(Raw::Move { x, y, modifiers }),
            Raw::Move {
                x: nx,
                y: ny,
                modifiers: nm,
            },
        ) if *modifiers == nm => {
            (*x, *y) = (nx, ny);
        }
        (
            Some(Raw::Scroll {
                x,
                y,
                dx,
                dy,
                phase,
                momentum,
                precise,
                modifiers,
            }),
            Raw::Scroll {
                x: nx,
                y: ny,
                dx: ndx,
                dy: ndy,
                phase: np,
                momentum: nmo,
                precise: npr,
                modifiers: nm,
            },
        ) if *phase == np
            && *momentum == nmo
            && *precise == npr
            && *modifiers == nm
            && np != Phase::Began =>
        {
            (*x, *y) = (nx, ny);
            *dx += ndx;
            *dy += ndy;
        }
        (_, next) => batch.push(next),
    }
}

/// Raw events in one helper request.
const MAX_BATCH: usize = 128;

struct View {
    id: u64,
    application: Application,
    pid: i32,
    window_id: u32,
    frame: Option<[u32; 2]>,
    pointer: Option<Pointer>,
}

struct Manual {
    tx: mpsc::Sender<Input>,
    #[cfg(windows)]
    feedback: Feedback,
    // Dropping this lane must also cancel the helper request already in flight.
    _cancel: oneshot::Sender<()>,
}

// A covered Chromium window can accept input without repainting. Keep only
// the recent manual actions, scoped to the lifetime of this input lane.
#[cfg(windows)]
#[derive(Default)]
struct Feedback {
    point: Option<[f64; 2]>,
    typed: String,
    at: Option<Instant>,
}

#[cfg(windows)]
impl Feedback {
    fn delivered(&mut self, request: &Value, answer: &Value) {
        let args = &request["arguments"];
        match request["tool"].as_str() {
            Some("click" | "drag" | "scroll") => {
                let (x, y) = if request["tool"] == "drag" { ("to_x", "to_y") } else { ("x", "y") };
                self.point = args[x].as_f64().zip(args[y].as_f64()).map(|(x, y)| [x, y]);
                self.typed.clear();
            }
            Some("type_text") if answer["dsh_live_edit"] == true => {
                if self.at.is_some_and(|at| at.elapsed() > Duration::from_secs(4)) {
                    self.typed.clear();
                }
                self.typed.push_str(args["text"].as_str().unwrap_or_default());
                if let Some((start, _)) = self.typed.char_indices().rev().nth(79) {
                    self.typed.drain(..start);
                }
            }
            _ => self.typed.clear(),
        }
        self.at = Some(Instant::now());
    }
}

#[cfg(windows)]
pub(super) fn feedback(session: &str, target: &Target) -> Option<Value> {
    let mut chats = CHATS.lock().unwrap();
    let chat = chats.get_mut(session).filter(|c| c.matches(target) && c.paused.is_some())?;
    let feedback = &mut chat.manual.as_mut()?.feedback;
    if feedback.at?.elapsed() > Duration::from_secs(4) {
        *feedback = Feedback::default();
        return None;
    }
    Some(json!({"point": feedback.point, "typed": feedback.typed}))
}

struct Chat {
    input_generation: u64,
    id: u64,
    agent: Weak<Agent>,
    provider: Weak<ComputerUse>,
    turn: u64,
    runtime: tokio::runtime::Handle,
    view: Option<View>,
    // A manual takeover is granted at an action boundary, never in the
    // middle of a drag. The next model call waits without occupying a thread.
    active: usize,
    paused: Option<watch::Sender<()>>,
    needs_read: bool,
    manual: Option<Manual>,
    input_failed: bool,
    sending: bool,
    stopped: bool,
    grants: Grants,
    /// Whether the agent was last told that the person watches this chat's
    /// window in Live View.
    told_watched: bool,
    /// The turn in which the agent last used the real pointer or keyboard.
    foreground_turn: Option<u64>,
    /// The turn in which the person declined a request for the real pointer
    /// that DSH made itself: it does not ask again in that turn.
    declined_turn: Option<u64>,
}

impl Chat {
    fn current(&self) -> bool {
        self.provider.strong_count() > 0
            && self
                .agent
                .upgrade()
                .is_some_and(|a| !a.is_disposed() && a.active_turn() == Some(self.turn))
    }

    fn snapshot(&self) -> Option<Target> {
        let view = self.view.as_ref()?;
        if self.stopped || !self.current() {
            return None;
        }
        Some(Target {
            pid: view.pid,
            window_id: view.window_id,
            app: view.application.name.clone(),
            generation: view.id,
            paused: self.paused.is_some(),
            busy: self.active != 0 || self.sending,
            input_failed: self.input_failed,
            pointer: view.pointer,
        })
    }

    fn matches(&self, target: &Target) -> bool {
        !self.stopped
            && self.current()
            && self.view.as_ref().is_some_and(|view| {
                (view.id, view.pid, view.window_id)
                    == (target.generation, target.pid, target.window_id)
            })
    }

    fn disarm(&mut self) {
        self.grants.clear();
        self.manual = None;
        self.paused = None;
        self.stopped = true;
        self.view = None;
    }
}

/// An in-flight authorized agent command. Dropping a cancelled call must also
/// release its dispatch slot. A replaced turn cannot publish into a newer one.
pub(super) struct Call {
    input_generation: u64,
    session: String,
    chat: u64,
}

impl Drop for Call {
    fn drop(&mut self) {
        if let Some(c) = CHATS
            .lock()
            .unwrap()
            .get_mut(&self.session)
            .filter(|c| c.id == self.chat)
        {
            c.active -= 1;
        }
    }
}

impl Call {
    pub(super) async fn enter(
        provider: &Arc<ComputerUse>,
        agent: &Arc<Agent>,
        tool: &str,
    ) -> Result<Self, HarnessError> {
        let session = agent.id().to_string();
        let turn = agent
            .active_turn()
            .ok_or_else(|| failed("Computer use needs an active turn.".into()))?;
        let mut wake = {
            let mut chats = CHATS.lock().unwrap();
            chats.retain(|_, chat| chat.current());
            let c = chats.entry(session.clone()).or_insert_with(|| Chat {
                input_generation: generation(),
                id: generation(),
                agent: Arc::downgrade(agent),
                provider: Arc::downgrade(provider),
                turn,
                runtime: tokio::runtime::Handle::current(),
                active: 0,
                view: None,
                paused: None,
                needs_read: false,
                manual: None,
                sending: false,
                input_failed: false,
                stopped: false,
                foreground_turn: None,
                declined_turn: None,
                grants: Grants::default(),
                told_watched: false,
            });
            if c.stopped
                || c.turn != turn
                || !c.agent.ptr_eq(&Arc::downgrade(agent))
                || !c.provider.ptr_eq(&Arc::downgrade(provider))
            {
                return Err(failed("Computer control was stopped.".into()));
            }
            if let Some(pause) = &c.paused {
                pause.subscribe()
            } else {
                if c.needs_read
                    && !matches!(tool, "get_window_state" | "list_windows" | "list_apps")
                {
                    return Err(interrupted());
                }
                c.active += 1;
                return Ok(Self {
                    session,
                    chat: c.id,
                    input_generation: c.input_generation,
                });
            }
        };
        let _ = wake.changed().await;
        // Do not run an action planned before a human edit, even on Resume.
        Err(interrupted())
    }

    /// An active turn alone is not enough after a takeover or Stop.
    pub(super) fn ready_for_input(&self) -> Result<(), HarnessError> {
        let chats = CHATS.lock().unwrap();
        if chats.get(&self.session).is_some_and(|c| {
            c.id == self.chat && c.input_generation == self.input_generation
                && c.current() && !c.stopped && !c.needs_read
                && c.paused.is_none() && !c.sending
        }) {
            Ok(())
        } else {
            Err(interrupted())
        }
    }

    pub(super) fn authorize(&self, app: &Application) -> Result<(), HarnessError> {
        let chats = CHATS.lock().unwrap();
        if !chats
            .get(&self.session)
            .is_some_and(|c| c.id == self.chat && !c.stopped && c.current())
        {
            return Err(interrupted());
        }
        if chats.values().any(|c| {
            (c.paused.is_some() || c.sending)
                && c.current()
                && c.view.as_ref().is_some_and(|v| {
                    app.pid == Some(i64::from(v.pid)) || app.id() == v.application.id()
                })
        }) {
            return Err(failed(
                "A person is controlling this application. Do not retry.".into(),
            ));
        }
        Ok(())
    }

    /// The window a person took over that this chat has not read since.
    pub(super) fn unread_window(&self) -> Option<(i64, i64)> {
        let chats = CHATS.lock().unwrap();
        let chat = chats.get(&self.session).filter(|c| c.id == self.chat && c.needs_read)?;
        chat.view.as_ref().map(|view| (view.pid.into(), view.window_id.into()))
    }

    /// The window a person took over is gone: a full read of any other window
    /// lets the chat act again.
    pub(super) fn window_closed(&self, pid: i64, window: i64) {
        if let Some(chat) = CHATS.lock().unwrap().get_mut(&self.session).filter(|c| {
            c.id == self.chat
                && c.needs_read
                && c.view.as_ref().is_some_and(|v| (i64::from(v.pid), i64::from(v.window_id)) == (pid, window))
        }) {
            chat.view = None;
        }
    }

    pub(super) fn show(&self, app: &Application, pid: i64, window: i64, fresh: bool) {
        let (Ok(pid), Ok(window_id)) = (i32::try_from(pid), u32::try_from(window)) else {
            return;
        };
        if pid <= 0 || window_id == 0 {
            return;
        }
        let mut chats = CHATS.lock().unwrap();
        let Some(c) = chats
            .get_mut(&self.session)
            .filter(|c| c.id == self.chat && !c.stopped)
        else {
            return;
        };
        let same = c.view.as_ref().is_some_and(|v| {
            (v.pid, v.window_id) == (pid, window_id) && v.application.id() == app.id()
        });
        // Listing windows, searching a partial tree or reading a sibling must
        // not unlock actions planned against a window the user just edited.
        if c.needs_read && !(fresh && (same || c.view.is_none())) {
            return;
        }
        c.needs_read = false;
        if same {
            return;
        }
        c.view = Some(View {
            id: generation(),
            application: app.clone(),
            pid,
            window_id,
            frame: None,
            pointer: None,
        });
        c.input_failed = false;
    }

    /// Whether this turn may run a foreground call in `window` without asking.
    pub(super) fn granted(&self, app: &Application, window: i64, now: Instant) -> bool {
        let Some(pid) = app.pid else { return false };
        CHATS
            .lock()
            .unwrap()
            .get_mut(&self.session)
            .filter(|c| c.id == self.chat && !c.stopped && c.paused.is_none())
            .is_some_and(|c| {
                c.provider.upgrade().is_some_and(|provider| !provider.access.denied(&self.session, app))
                    && (full_control(&self.session) || c.grants.covers(&app.id(), pid, window, now))
            })
    }

    /// Keep a lasting foreground answer: a window or application grant for
    /// the rest of this turn, or full control of the chat.
    pub(super) fn grant(&self, answer: Foreground, app: &Application, window: i64, now: Instant) {
        let Some(pid) = app.pid else { return };
        let mut chats = CHATS.lock().unwrap();
        let Some(c) = chats
            .get_mut(&self.session)
            .filter(|c| c.id == self.chat && c.input_generation == self.input_generation && !c.stopped && c.current() && c.paused.is_none())
        else {
            return;
        };
        // A refusal in another chat can race this reply. Check under the same
        // lock as revoke so a late reply cannot restore a retired live grant.
        if c.provider.upgrade().is_none_or(|provider| provider.access.denied(&self.session, app)) {
            return;
        }
        if answer == Foreground::Chat {
            FULL.lock().unwrap().insert(self.session.clone(), now);
        } else {
            c.grants.give(answer, &app.id(), pid, window, now);
        }
        drop(chats);
        armed_changed();
    }

    /// Give the chat full control, as the answer "Allow full control for this
    /// chat" does, for an action that reaches beyond one window.
    pub(super) fn grant_full(&self, now: Instant) {
        let chats = CHATS.lock().unwrap();
        if chats
            .get(&self.session)
            .is_some_and(|c| c.id == self.chat && c.input_generation == self.input_generation && !c.stopped && c.current() && c.paused.is_none())
        {
            FULL.lock().unwrap().insert(self.session.clone(), now);
        }
        drop(chats);
        armed_changed();
    }

    /// Whether the person declined, in this turn, a request for the real
    /// pointer that DSH made itself.
    pub(super) fn declined(&self) -> bool {
        CHATS
            .lock()
            .unwrap()
            .get(&self.session)
            .filter(|c| c.id == self.chat)
            .is_some_and(|c| c.declined_turn == Some(c.turn))
    }

    /// Remember for this turn that the person declined such a request.
    pub(super) fn decline(&self) {
        if let Some(c) = CHATS
            .lock()
            .unwrap()
            .get_mut(&self.session)
            .filter(|c| c.id == self.chat)
        {
            c.declined_turn = Some(c.turn);
        }
    }

    /// Whether this call's chat has full control.
    pub(super) fn full(&self) -> bool {
        full_control(&self.session)
    }

    /// Whether a viewer shows this chat's window, so the helper should report
    /// where the agent aims.
    pub(super) fn watched(&self) -> bool {
        CHATS
            .lock()
            .unwrap()
            .get(&self.session)
            .filter(|c| c.id == self.chat && !c.stopped)
            .and_then(|c| c.view.as_ref())
            .is_some_and(|view| view.frame.is_some())
    }

    /// A line for the agent when the person started or stopped watching this
    /// chat's window since the agent was last told.
    pub(super) fn watch_note(&self) -> Option<&'static str> {
        let mut chats = CHATS.lock().unwrap();
        let c = chats
            .get_mut(&self.session)
            .filter(|c| c.id == self.chat && !c.stopped)?;
        let watched = c.view.as_ref().is_some_and(|view| view.frame.is_some());
        if watched == c.told_watched {
            return None;
        }
        c.told_watched = watched;
        Some(watch_line(watched))
    }

    /// Keep the helper's `dsh_pointer` (`{window_id, x, y}`) when it is for
    /// the window this chat shows. Anything else is ignored.
    pub(super) fn point(&self, pointer: &Value) {
        let (Some(window), Some(x), Some(y)) = (
            pointer["window_id"].as_u64(),
            pointer["x"].as_f64(),
            pointer["y"].as_f64(),
        ) else {
            return;
        };
        if !((0.0..1.0).contains(&x) && (0.0..1.0).contains(&y)) {
            return;
        }
        let mut chats = CHATS.lock().unwrap();
        let Some(view) = chats
            .get_mut(&self.session)
            .filter(|c| c.id == self.chat && !c.stopped)
            .and_then(|c| c.view.as_mut())
            .filter(|view| u64::from(view.window_id) == window)
        else {
            return;
        };
        view.pointer = Some(Pointer {
            x,
            y,
            seq: generation(),
        });
    }
}

pub(super) fn interrupted() -> HarnessError {
    failed("Manual control interrupted this operation. Do not replay it. Read get_window_state on the same window without query or since and check the user's changes first.".into())
}

/// Read only the active, approved target of this exact chat.
pub fn target(session: &str) -> Option<Target> {
    CHATS.lock().unwrap().get(session)?.snapshot()
}

/// How often a parked window checks whether its turn is over.
const PARK_CHECK: Duration = Duration::from_millis(500);

/// Put a parked window back once the chat of `call` stops or its turn ends,
/// or the provider goes away.
pub(super) fn restore_when_done(provider: &Arc<ComputerUse>, call: &Call, pid: i64, window: i64) {
    let (session, chat) = (call.session.clone(), call.chat);
    let provider = Arc::downgrade(provider);
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(PARK_CHECK).await;
            let going = CHATS
                .lock()
                .unwrap()
                .get(&session)
                .is_some_and(|c| c.id == chat && !c.stopped && c.current());
            if !going {
                break;
            }
        }
        if let Some(provider) = provider.upgrade() {
            let restore =
                json!({ "method": "park", "action": "restore", "pid": pid, "window_id": window });
            let _ = provider.helper.request(restore).await;
        }
    });
}

fn watch_line(watched: bool) -> &'static str {
    if watched {
        "The person is watching this window in Live View and can take over at any time. If an action is interrupted, read the window before acting again."
    } else {
        "The person stopped watching this window in Live View."
    }
}

/// Bind manual input to a frame actually received, not just a requested stream.
pub fn frame(session: &str, target: &Target, width: u32, height: u32) {
    let mut chats = CHATS.lock().unwrap();
    if let Some(c) = chats.get_mut(session).filter(|c| c.matches(target)) {
        let view = c.view.as_mut().unwrap();
        view.frame = ((1..=MAX_FRAME_EDGE).contains(&width)
            && (1..=MAX_FRAME_EDGE).contains(&height))
        .then_some([width, height]);
    }
}

/// One bounded, ordered manual input lane. No queued command survives detach.
pub fn take_over(session: &str, target: &Target) -> bool {
    if !crate::rollout::rollout().manual {
        return false;
    }
    let mut chats = CHATS.lock().unwrap();
    // A call may still be resolving its target. Do not interleave a manual
    // hand-off with an in-flight batch, including one from a sibling chat.
    if chats.iter().any(|(id, c)| {
        c.current() && (c.active > 0 || c.sending || (id != session && c.paused.is_some()))
    }) {
        return false;
    }
    let Some(c) = chats.get_mut(session).filter(|c| c.matches(target)) else {
        return false;
    };
    if c.view.as_ref().and_then(|v| v.frame).is_none() {
        return false;
    }
    c.paused.get_or_insert_with(|| watch::channel(()).0);
    // A person who takes over ends any foreground control they granted.
    c.grants.clear();
    end_full(|id| id == session);
    c.needs_read = true;
    c.input_failed = false;
    if c.manual.is_none() {
        let (tx, rx) = mpsc::channel(256);
        let (cancel, closed) = oneshot::channel();
        c.manual = Some(Manual {
            tx,
            #[cfg(windows)]
            feedback: Feedback::default(),
            _cancel: cancel,
        });
        c.runtime
            .spawn(deliver(session.to_owned(), target.clone(), closed, rx));
    }
    true
}

pub fn input(session: &str, target: &Target, input: Input) -> bool {
    #[cfg(windows)]
    if matches!(input, Input::Raw(_)) {
        return false;
    }
    let mut chats = CHATS.lock().unwrap();
    let Some(c) = chats
        .get_mut(session)
        .filter(|c| c.matches(target) && c.paused.is_some())
    else {
        return false;
    };
    let droppable = matches!(&input, Input::Raw(raw) if raw.droppable());
    let sent = match c.manual.as_ref() {
        None => false,
        Some(lane) => match lane.tx.try_send(input) {
            Ok(()) => true,
            Err(mpsc::error::TrySendError::Full(_)) => droppable,
            Err(mpsc::error::TrySendError::Closed(_)) => false,
        },
    };
    if !sent {
        c.input_failed = true;
        c.manual = None; // never forward text behind a dropped click
        return false;
    }
    true
}

/// Whether a person's input lane to the chat's window is open.
pub(super) fn driven(session: &str) -> bool {
    CHATS.lock().unwrap().get(session).is_some_and(|c| c.manual.is_some())
}

pub fn detach(session: &str, expected: &Target) {
    if let Some(c) = CHATS
        .lock()
        .unwrap()
        .get_mut(session)
        .filter(|c| c.view.as_ref().is_some_and(|v| v.id == expected.generation))
    {
        c.manual = None;
        if let Some(view) = &mut c.view {
            view.frame = None;
        }
    }
}

pub fn resume(session: &str, expected: &Target) -> bool {
    let mut chats = CHATS.lock().unwrap();
    let Some(c) = chats
        .get_mut(session)
        .filter(|c| c.matches(expected) && !c.sending)
    else {
        return false;
    };
    c.manual = None;
    c.paused.take().is_some()
}

pub fn stop(session: &str, expected: &Target) {
    let agent = {
        let mut chats = CHATS.lock().unwrap();
        let Some(c) = chats.get_mut(session).filter(|c| c.matches(expected)) else {
            return;
        };
        c.disarm();
        end_full(|id| id == session);
        c.agent.upgrade()
    };
    if let Some(agent) = agent {
        let _ = agent.cancel(CancelCause::User, true);
    }
}

/// Foreground calls running now, across every chat.
static FOREGROUND_CALLS: AtomicUsize = AtomicUsize::new(0);
static ARMED_HOOK: OnceLock<fn()> = OnceLock::new();
static FOREGROUND_STARTED: LazyLock<tokio::sync::Notify> = LazyLock::new(tokio::sync::Notify::new);

/// Resolves when foreground control may have started since the last wait.
/// Works on any executor.
pub async fn foreground_started() {
    FOREGROUND_STARTED.notified().await;
}

/// Call `hook` whenever foreground control may have started: a foreground
/// call begins or a lasting grant is given. The host then registers its stop
/// shortcut and polls [`foreground_armed`] until it is false. The first hook
/// set is kept.
pub fn on_foreground(hook: fn()) {
    let _ = ARMED_HOOK.set(hook);
}

fn armed_changed() {
    if let Some(hook) = ARMED_HOOK.get() {
        hook();
    }
    FOREGROUND_STARTED.notify_one();
}

/// Held while one foreground call runs.
pub(super) struct ForegroundCall(());

impl ForegroundCall {
    /// Start a foreground call of `call`'s chat, whose turn then counts as
    /// under foreground control until it ends or is stopped.
    pub(super) fn begin(call: &Call) -> Self {
        if let Some(c) = CHATS
            .lock()
            .unwrap()
            .get_mut(&call.session)
            .filter(|c| c.id == call.chat)
        {
            c.foreground_turn = Some(c.turn);
        }
        // Full control lapses only after an hour without a foreground call.
        let now = Instant::now();
        if let Some(used) = FULL.lock().unwrap().get_mut(&call.session)
            && now < *used + crate::grants::FULL_IDLE
        {
            *used = now;
        }
        FOREGROUND_CALLS.fetch_add(1, Ordering::AcqRel);
        armed_changed();
        Self(())
    }
}

/// Whether the host shows a compact control while foreground control runs,
/// and so answers [`host_clear`].
static HOST_WATCHES: AtomicBool = AtomicBool::new(false);
/// Whether the host's own windows are out of the way of the real pointer.
static HOST_CLEAR: AtomicBool = AtomicBool::new(false);
/// Whether the host shows a Live View pop-out panel above other windows.
static POPOUT_SHOWN: AtomicBool = AtomicBool::new(false);
/// Whether that pop-out lets clicks through to the windows under it.
static POPOUT_CLEAR: AtomicBool = AtomicBool::new(false);
/// How long a foreground call waits for the host's windows to get out of
/// the way.
const HOST_CLEAR_WAIT: Duration = Duration::from_millis(1500);

/// The host hides its windows while foreground control runs: foreground
/// calls wait for [`set_host_clear`] before they move the pointer.
pub fn host_watches(watches: bool) {
    HOST_WATCHES.store(watches, Ordering::Release);
}

/// The host's windows are hidden, or the person chose to keep them shown.
pub fn set_host_clear(clear: bool) {
    HOST_CLEAR.store(clear, Ordering::Release);
}

/// Whether a Live View pop-out panel shows, and whether it lets clicks
/// through now. While one shows, foreground calls wait for it to.
pub fn set_popout_clear(shown: bool, clear: bool) {
    POPOUT_CLEAR.store(clear, Ordering::Release);
    POPOUT_SHOWN.store(shown, Ordering::Release);
}

/// Whether nothing of the host's is in the way of the real pointer.
fn host_is_clear() -> bool {
    (!HOST_WATCHES.load(Ordering::Acquire) || HOST_CLEAR.load(Ordering::Acquire))
        && (!POPOUT_SHOWN.load(Ordering::Acquire) || POPOUT_CLEAR.load(Ordering::Acquire))
}

/// Wait, at most [`HOST_CLEAR_WAIT`], until the host's windows, the small
/// chat and any Live View pop-out, are out of the way of a foreground call
/// that has begun.
pub(super) async fn host_clear() {
    let until = Instant::now() + HOST_CLEAR_WAIT;
    while !host_is_clear() && Instant::now() < until {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

impl Drop for ForegroundCall {
    fn drop(&mut self) {
        FOREGROUND_CALLS.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Whether DSH may move the real pointer or type now: a foreground call is
/// running, or a current turn holds an unexpired grant.
pub fn foreground_armed() -> bool {
    FOREGROUND_CALLS.load(Ordering::Acquire) > 0 || granted_in(|_| true)
}

/// Whether a foreground call is running now.
pub fn foreground_call_running() -> bool {
    FOREGROUND_CALLS.load(Ordering::Acquire) > 0
}

/// Whether foreground control is in use: [`foreground_armed`], or a current
/// turn that already used the real pointer or keyboard and was not stopped.
/// The host keeps its compact control, the glow and the stop shortcut for as
/// long as this holds.
pub fn foreground_active() -> bool {
    foreground_armed()
        || CHATS
            .lock()
            .unwrap()
            .values()
            .any(|c| !c.stopped && c.foreground_turn == Some(c.turn) && c.current())
}

/// Whether a current turn of a picked chat holds an unexpired grant.
pub(super) fn granted_in(pick: impl Fn(&str) -> bool) -> bool {
    let now = Instant::now();
    CHATS.lock().unwrap().iter().any(|(session, c)| {
        pick(session)
            && !c.stopped
            && c.current()
            && c.grants.until().is_some_and(|until| now < until)
    })
}

/// Stop computer use in every chat at once: end grants and takeovers, refuse
/// queued calls and cancel each agent's turn, which cancels its running
/// driver call. Returns how many chats were stopped. Input the driver already
/// posted cannot be taken back.
pub fn emergency_stop() -> usize {
    stop_chats(|_| true)
}

pub(super) fn stop_chats(pick: impl Fn(&str) -> bool) -> usize {
    let agents: Vec<_> = {
        let mut chats = CHATS.lock().unwrap();
        chats
            .iter_mut()
            .filter(|(session, c)| pick(session) && !c.stopped && c.current())
            .map(|(_, c)| c)
            .map(|c| {
                c.disarm();
                c.agent.clone()
            })
            .collect()
    };
    end_full(&pick);
    for agent in agents.iter().filter_map(Weak::upgrade) {
        let _ = agent.cancel(CancelCause::User, true);
    }
    agents.len()
}

pub(super) fn revoke(provider: &ComputerUse, app: Option<&str>) {
    let mut chats = CHATS.lock().unwrap();
    // Revoked access is never covered by full control: ask again.
    end_full(|_| true);
    for c in chats.values_mut() {
        if !std::ptr::eq(c.provider.as_ptr(), provider) {
            continue;
        }
        // An in-flight question or queued input may target another window.
        // A later retry must not restore an older dispatch's authority.
        c.input_generation = generation();
        if let Some(id) = app {
            c.grants.end_app(id);
        }
        if app.is_none_or(|id| c.view.as_ref().is_some_and(|v| v.application.id() == id)) {
            c.disarm();
        }
    }
}

/// One lane's Live View stream: opened on its first raw event, closed with
/// the lane so the helper releases held keys and buttons.
#[derive(Default)]
struct Stream {
    /// Whether the window takes button presses from the stream. Chromium
    /// applications do not; their left clicks and drags take the press path.
    buttons: Option<bool>,
    /// A left press on such a window: where and when it began.
    press: Option<((f64, f64), Instant)>,
    /// The application was checked once for this lane.
    checked: bool,
    opened: Option<Arc<ComputerUse>>,
}

impl Stream {
    /// Split a batch for a window without stream presses: left presses
    /// become a click or drag on release; other presses are dropped.
    fn split(&mut self, batch: Vec<Raw>, size: [u32; 2]) -> (Vec<Raw>, Vec<Input>) {
        if self.buttons != Some(false) {
            return (batch, Vec::new());
        }
        let (mut raw, mut legacy) = (Vec::new(), Vec::new());
        for event in batch {
            match event {
                Raw::Press {
                    x,
                    y,
                    button: Button::Left,
                    down: true,
                    ..
                } => self.press = Some(((x, y), Instant::now())),
                Raw::Press {
                    x,
                    y,
                    button: Button::Left,
                    down: false,
                    ..
                } => {
                    let Some((from, at)) = self.press.take() else {
                        continue;
                    };
                    let moved = ((x - from.0) * f64::from(size[0]))
                        .hypot((y - from.1) * f64::from(size[1]));
                    legacy.push(if moved < 3.0 {
                        Input::Click { x, y }
                    } else {
                        Input::Drag {
                            from,
                            to: (x, y),
                            duration_ms: at.elapsed().as_millis().clamp(50, 2500) as u64,
                        }
                    });
                }
                Raw::Press { .. } => {}
                Raw::Move { .. } if self.press.is_some() => {}
                other => raw.push(other),
            }
        }
        (raw, legacy)
    }
}

enum Delivery {
    One(Input),
    Raw(Vec<Raw>),
}

async fn deliver(
    session: String,
    target: Target,
    mut closed: oneshot::Receiver<()>,
    mut rx: mpsc::Receiver<Input>,
) {
    let mut stream = Stream::default();
    let mut pending: Option<Input> = None;
    loop {
        let event = match pending.take() {
            Some(event) => event,
            None => match rx.recv().await {
                Some(event) => event,
                None => break,
            },
        };
        let delivery = match event {
            Input::Raw(first) => {
                let mut batch = vec![first];
                while batch.len() < MAX_BATCH {
                    match rx.try_recv() {
                        Ok(Input::Raw(next)) => coalesce(&mut batch, next),
                        Ok(other) => {
                            pending = Some(other);
                            break;
                        }
                        Err(_) => break,
                    }
                }
                Delivery::Raw(batch)
            }
            other => Delivery::One(other),
        };
        if !deliver_one(&session, &target, &mut closed, delivery, &mut stream).await {
            break;
        }
    }
    if let Some(provider) = stream.opened.take() {
        let close = json!({"method":"stream", "pid":target.pid, "window_id":target.window_id, "close":true});
        let _ = tokio::time::timeout(
            std::time::Duration::from_secs(2),
            provider.helper.request(close),
        )
        .await;
    }
}

/// Deliver one input or one batch of streamed events. False ends the lane.
async fn deliver_one(
    session: &str,
    target: &Target,
    closed: &mut oneshot::Receiver<()>,
    delivery: Delivery,
    stream: &mut Stream,
) -> bool {
    let (provider, app, size, id) = {
        let mut chats = CHATS.lock().unwrap();
        let Some(c) = chats.get_mut(session).filter(|c| c.matches(target)) else {
            return false;
        };
        if closed.try_recv() != Err(oneshot::error::TryRecvError::Empty) {
            return false;
        }
        let Some(provider) = c.provider.upgrade() else {
            return false;
        };
        let view = c.view.as_ref().unwrap();
        let Some(size) = view.frame else { return false };
        c.sending = true;
        (provider, view.application.clone(), size, c.id)
    };
    let started = Instant::now();
    let mut tool = "invalid";
    let mut path = String::new();
    #[cfg(windows)]
    let mut delivered = None;
    let operation = provider.access.during(session, &app, async {
        // Resolve the app again after handoff, just like a permission
        // question. Window reuse by another process must fail closed.
        let check = || async {
            let actual = provider
                .helper
                .request(
                    json!({"method":"application", "pid":target.pid, "windowId":target.window_id}),
                )
                .await
                .map_err(failed)?;
            let actual = Application::from_helper(&actual);
            if actual.pid != Some(target.pid.into())
                || actual.id() != app.id()
                || !CHATS
                    .lock()
                    .unwrap()
                    .get(session)
                    .is_some_and(|c| c.matches(target))
            {
                return Err(interrupted());
            }
            refuse_itself(&actual)
        };
        let inputs = match delivery {
            Delivery::One(input) => vec![input],
            Delivery::Raw(batch) => {
                tool = "stream";
                path = "stream".to_owned();
                if !stream.checked {
                    check().await?;
                    stream.checked = true;
                }
                let window =
                    json!({"method":"stream", "pid":target.pid, "window_id":target.window_id});
                if stream.buttons.is_none() {
                    let mut open = window.clone();
                    open["open"] = json!(true);
                    let opened = provider.helper.request(open).await.map_err(failed)?;
                    stream.buttons = Some(opened["buttons"] != false);
                    stream.opened = Some(provider.clone());
                }
                let (raw, legacy) = stream.split(batch, size);
                if !raw.is_empty() {
                    let mut request = window;
                    request["events"] = Value::Array(raw.iter().map(Raw::json).collect());
                    provider.helper.request(request).await.map_err(failed)?;
                }
                legacy
            }
        };
        for input in inputs {
            let request = packet(target, size, input).ok_or_else(interrupted)?;
            let name = request["tool"].as_str().unwrap_or_default();
            tool = ["click", "scroll", "drag", "type_text", "press_key"]
                .into_iter()
                .find(|known| *known == name)
                .unwrap_or("invalid");
            check().await?;
            #[cfg(windows)]
            let receipt = request.clone();
            let answer = provider.helper.request(request).await.map_err(failed)?;
            path = route(&answer).to_owned();
            // A Live View click on a page spot with nothing to press sent no
            // input at all: a no-op for the person, not a failed delivery.
            if answer["structuredContent"]["code"] == "live_press_unavailable" {
                continue;
            }
            if answer["isError"] == true
                || !answer["structuredContent"]["user_disturbance"].is_null()
            {
                return Err(interrupted());
            }
            #[cfg(windows)]
            {
                delivered = Some((receipt, answer));
            }
        }
        Ok(())
    });
    let sent = tokio::select! {
        biased;
        _ = &mut *closed => None,
        result = operation => Some(result),
    };
    // One line per delivery, without coordinates or text: the route a click
    // took is the evidence when a target app misbehaves. A stream of moves
    // logs only when it fails, to keep the log readable.
    // Wall-clock milliseconds, to match a target app's crash report.
    if tool != "stream" || !matches!(sent, Some(Ok(()))) {
        let at = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_millis());
        eprintln!(
            "DSH live view: input {tool} via {path} at {at}: {} in {} ms",
            match &sent {
                None => "closed",
                Some(Ok(())) => "ok",
                Some(Err(_)) => "refused",
            },
            started.elapsed().as_millis(),
        );
    }
    let mut chats = CHATS.lock().unwrap();
    let Some(c) = chats.get_mut(session).filter(|c| c.id == id) else {
        return false;
    };
    c.sending = false;
    let Some(sent) = sent else { return false };
    c.input_failed |= sent.is_err();
    if c.input_failed {
        // A failed focus click must not be followed by queued text.
        c.manual = None;
        return false;
    }
    #[cfg(windows)]
    if let Some((request, answer)) = delivered
        && closed.try_recv() == Err(oneshot::error::TryRecvError::Empty)
        && c.matches(target)
        && let Some(lane) = &mut c.manual
    {
        lane.feedback.delivered(&request, &answer);
    }
    true
}

/// The route a delivered input took, for the log, from the driver's
/// published action result (`route`) or a refusal's own code. Never page text.
fn route(answer: &Value) -> &'static str {
    let result = &answer["structuredContent"];
    if result["code"] == "live_press_unavailable" {
        return "none";
    }
    match result["route"].as_str() {
        Some("accessibility" | "dom") => "ax",
        Some("synthetic_events" | "global_input" | "trusted_input") => "routed",
        Some("system_api") => "system",
        _ => "unreported",
    }
}

fn packet(target: &Target, size: [u32; 2], event: Input) -> Option<Value> {
    let valid = |(x, y): (f64, f64)| (0.0..1.0).contains(&x) && (0.0..1.0).contains(&y);
    let (tool, mut args) = match event {
        Input::Click { x, y } if valid((x, y)) => ("click", json!({"x":x,"y":y})),
        Input::Scroll { x, y, delta } if valid((x, y)) && delta != 0 => (
            "scroll",
            json!({"x":x,"y":y,
            "by":"line", "direction": if delta>0 { "up" } else { "down" }, "amount":delta.unsigned_abs().min(50)}),
        ),
        Input::Drag {
            from,
            to,
            duration_ms,
        } if valid(from) && valid(to) => (
            "drag",
            json!({
            "from_x":from.0,"from_y":from.1,"to_x":to.0,"to_y":to.1,"duration_ms":duration_ms.clamp(60,600)}),
        ),
        Input::Text(text) if !text.is_empty() && text.len() <= 4096 => {
            ("type_text", json!({"text":text}))
        }
        Input::Key { key, modifiers }
            if !key.is_empty()
                && key.len() <= 32
                && modifiers.len() <= 4
                && modifiers
                    .iter()
                    .all(|m| matches!(m.as_str(), "cmd" | "shift" | "ctrl" | "option")) =>
        {
            ("press_key", json!({"key":key,"modifiers":modifiers}))
        }
        _ => return None,
    };
    if matches!(tool, "click" | "drag" | "scroll") {
        args["dsh_live_frame"] = json!(size);
    }
    if tool == "click" && crate::rollout::rollout().live_press {
        args["dsh_live_press"] = json!(true);
    }
    args["pid"] = json!(target.pid);
    args["window_id"] = json!(target.window_id);
    args["delivery_mode"] = json!("background");
    // A person already sees the result. Keep the SDK's detached focus guard
    // but don't serialize a 300 ms window-watch wait behind each keystroke.
    args["post_action_wait"] = json!("none");
    args["session"] = json!("dsh-live");
    Some(json!({"method":"live", "tool":tool, "arguments":args}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn feedback_only_shows_acknowledged_text_and_clears_on_new_input() {
        let mut feedback = Feedback::default();
        let click = json!({"tool":"click", "arguments":{"x":0.25,"y":0.75}});
        feedback.delivered(&click, &json!({}));
        assert_eq!(feedback.point, Some([0.25, 0.75]));
        let text = json!({"tool":"type_text", "arguments":{"text":"é"}});
        feedback.delivered(&text, &json!({}));
        assert!(feedback.typed.is_empty());
        let edit = json!({"dsh_live_edit":true});
        for _ in 0..100 {
            feedback.delivered(&text, &edit);
        }
        assert_eq!(feedback.typed, "é".repeat(80));
        feedback.delivered(&click, &json!({}));
        assert!(feedback.typed.is_empty());
        feedback.delivered(&text, &edit);
        feedback.delivered(&json!({"tool":"press_key"}), &json!({}));
        assert!(feedback.typed.is_empty());
    }

    #[test]
    fn the_delivery_log_names_the_published_route() {
        let published =
            |route: &str| json!({"structuredContent": {"route": route, "summary": "x"}});
        assert_eq!(route(&published("accessibility")), "ax");
        assert_eq!(route(&published("synthetic_events")), "routed");
        assert_eq!(route(&published("global_input")), "routed");
        let refused =
            json!({"isError": true, "structuredContent": {"code": "live_press_unavailable"}});
        assert_eq!(route(&refused), "none");
        assert_eq!(
            route(&json!({"content": [{"type": "text", "text": "Posted click"}]})),
            "unreported"
        );
    }

    #[test]
    fn streamed_moves_and_scrolls_merge_but_presses_and_phases_stay() {
        let at = |x: f64| Raw::Move {
            x,
            y: 0.5,
            modifiers: Vec::new(),
        };
        let scroll = |dy: f64, phase: Phase| Raw::Scroll {
            x: 0.5,
            y: 0.5,
            dx: 0.0,
            dy,
            phase,
            momentum: Phase::None,
            precise: true,
            modifiers: vec!["control"],
        };
        let mut batch = vec![at(0.1)];
        for event in [
            at(0.2),
            at(0.3),
            scroll(1.0, Phase::Began),
            scroll(2.0, Phase::Changed),
            scroll(3.0, Phase::Changed),
            scroll(0.0, Phase::Ended),
        ] {
            coalesce(&mut batch, event);
        }
        assert_eq!(batch.len(), 4);
        assert_eq!(batch[0], at(0.3));
        assert!(matches!(batch[2], Raw::Scroll { dy, phase: Phase::Changed, .. } if dy == 5.0));
        assert!(at(0.1).droppable() && scroll(1.0, Phase::Changed).droppable());
        assert!(!scroll(0.0, Phase::Ended).droppable());
        assert_eq!(batch[1].json()["m"], json!(["control"]));
    }

    #[test]
    fn a_window_without_stream_presses_gets_left_clicks_and_drags_instead() {
        let press = |x: f64, button: Button, down: bool| Raw::Press {
            x,
            y: 0.5,
            button,
            down,
            modifiers: Vec::new(),
        };
        let mut stream = Stream {
            buttons: Some(false),
            ..Stream::default()
        };
        let (raw, legacy) = stream.split(
            vec![
                press(0.5, Button::Left, true),
                Raw::Move {
                    x: 0.6,
                    y: 0.5,
                    modifiers: Vec::new(),
                },
                press(0.5, Button::Left, false),
                press(0.5, Button::Right, true),
                Raw::Key {
                    key: "a".into(),
                    down: true,
                    repeat: false,
                    modifiers: Vec::new(),
                },
            ],
            [1000, 800],
        );
        assert_eq!(raw.len(), 1, "only the key is streamed");
        assert!(matches!(legacy[..], [Input::Click { .. }]));
        let (_, legacy) = stream.split(
            vec![
                press(0.1, Button::Left, true),
                press(0.4, Button::Left, false),
            ],
            [1000, 800],
        );
        assert!(matches!(legacy[..], [Input::Drag { .. }]));
        let mut open = Stream {
            buttons: Some(true),
            ..Stream::default()
        };
        let (raw, legacy) = open.split(vec![press(0.5, Button::Middle, true)], [1000, 800]);
        assert_eq!((raw.len(), legacy.len()), (1, 0));
    }
}
