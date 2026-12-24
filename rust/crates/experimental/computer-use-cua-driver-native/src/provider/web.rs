//! Live View for DSH in a browser. One page follows one chat over one ordered
//! channel (`liveView/follow`): the page hears which window the agent works
//! in, asks for pictures only while its Live View is open, and sends the
//! person's input in the order it was made.
//!
//! Takeover and input go through [`live`], the Mac app's own path, with every
//! check it makes. Pictures come from the program that shows DSH's windows,
//! which streams them as they change ([`Pictures`]), or else from the helper,
//! one at a time ([`stills`]). At most [`CREDIT`] are on their way to a page.
//! Nothing here stores or logs a picture.
//!
//! A takeover from a page ends [`LEASE`] after the page went away, so a
//! closed tab or a lost connection never leaves the agent paused.
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, OnceLock, Weak};
use std::time::{Duration, Instant};

use dsh_prelude::serde_json::{Value, json};
use dsh_prelude::tokio;
use tokio::sync::{Notify, mpsc};

use super::ComputerUse;
use super::live::{self, Input, Target};
use crate::rollout::rollout;

/// The driver session the helper's pictures are taken in, so they never
/// change the agent's element tokens or picture coordinates.
const SESSION: &str = "dsh-web-view";
/// Limits of a picture's long edge, in pixels, and of pictures a second.
const EDGES: (u64, u64) = (320, 2560);
/// The largest picture the helper takes for a page.
const STILL_EDGE: u32 = 1600;
const RATES: (u64, u64) = (15, 60);
/// Pictures sent to a page that it has not taken yet.
const CREDIT: u8 = 2;
/// How often the chat's window is compared with what the page knows.
const LOOK: Duration = Duration::from_millis(100);
/// How long a takeover outlives the page that made it.
const LEASE: Duration = if cfg!(test) { Duration::from_millis(300) } else { Duration::from_secs(8) };
/// Messages to a page that stopped reading, before it counts as gone.
const BACKLOG: usize = 64;

/// The window a page watches, and how large and often its pictures are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ask {
    pub pid: i32,
    pub window_id: u32,
    pub edge: u32,
    pub rate: u32,
}

/// What a picture source reports.
pub enum Seen {
    /// One JPEG picture, in base64.
    Picture { width: u32, height: u32, data: String },
    /// The source ended by itself: `hidden`, `target`, `permission` or
    /// `capture`, the reasons of the Mac app's own Live View.
    Ended(&'static str),
}

/// Where a source reports to.
pub type Sink = mpsc::UnboundedSender<Seen>;

/// A running picture source. Dropping it ends the capture.
pub trait Stream: Send {
    /// Send the next picture that differs from the last one sent.
    fn want(&mut self);
    fn tune(&mut self, edge: u32, rate: u32);
    /// Whether input for the window may be sent now: it is the same window,
    /// in the same place, and the Mac is unlocked.
    fn check(&self) -> bool {
        true
    }
    /// Input was sent, so a change is likely.
    fn nudge(&mut self) {}
}

/// Window pictures from the program that shows DSH's windows, as they change.
#[derive(Clone, Copy)]
pub struct Pictures {
    pub open: fn(Ask, Sink) -> Box<dyn Stream>,
    pub locked: fn() -> bool,
}

static PICTURES: OnceLock<Pictures> = OnceLock::new();

/// Let pages watch through `pictures`. The first one set is kept.
pub fn serve_pictures(pictures: Pictures) {
    let _ = PICTURES.set(pictures);
}

/// One page's view of one chat.
struct Follower {
    provider: Weak<ComputerUse>,
    pictures: Option<Pictures>,
    session: String,
    out: mpsc::Sender<Value>,
    told: Option<Value>,
    /// The last command of the page that was carried out.
    seen: u64,
    watch: Option<Watch>,
    /// The window this page took over and has not given back.
    took: Option<u64>,
}

/// An open Live View of a page.
struct Watch {
    id: u64,
    target: Target,
    ask: Ask,
    source: Box<dyn Stream>,
    seen: mpsc::UnboundedReceiver<Seen>,
    /// Pictures come from the helper, not from [`Pictures`].
    still: bool,
    /// Why [`Pictures`] could not show the window, when it could not.
    failed: Option<&'static str>,
    credit: u8,
    shown: bool,
}

/// The page is gone, or it broke the rules of the channel.
struct Gone;

impl ComputerUse {
    /// Follow `session` for one page until `up` closes or the returned
    /// channel is dropped.
    #[must_use]
    pub fn web_follow(self: &Arc<Self>, session: String, up: mpsc::Receiver<Value>) -> mpsc::Receiver<Value> {
        self.follow_with(session, up, PICTURES.get().copied())
    }

    pub(super) fn follow_with(
        self: &Arc<Self>,
        session: String,
        up: mpsc::Receiver<Value>,
        pictures: Option<Pictures>,
    ) -> mpsc::Receiver<Value> {
        let (out, page) = mpsc::channel(BACKLOG);
        let follower = Follower {
            provider: Arc::downgrade(self),
            pictures,
            session,
            out,
            told: None,
            seen: 0,
            watch: None,
            took: None,
        };
        tokio::spawn(follower.run(up));
        page
    }
}

impl Follower {
    async fn run(mut self, mut up: mpsc::Receiver<Value>) {
        let mut look = tokio::time::interval(LOOK);
        look.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            let going = tokio::select! {
                () = self.out.closed() => Err(Gone),
                command = up.recv() => match command {
                    Some(command) => self.obey(&command),
                    None => Err(Gone),
                },
                seen = next(&mut self.watch) => self.show(seen),
                _ = look.tick() => Ok(()),
            };
            if going.is_err() || self.tell().is_err() {
                break;
            }
        }
        if let Some(watch) = self.watch.take() {
            live::detach(&self.session, &watch.target);
        }
        if let Some(generation) = self.took {
            let session = std::mem::take(&mut self.session);
            tokio::spawn(give_back(session, generation));
        }
    }

    fn send(&self, message: Value) -> Result<(), Gone> {
        self.out.try_send(message).map_err(|_| Gone)
    }

    /// Tell the page about the chat's window when that changed.
    fn tell(&mut self) -> Result<(), Gone> {
        let flags = rollout();
        let on = flags.web_view && self.provider.strong_count() > 0;
        let mut target = live::target(&self.session).filter(|_| on);
        // Nothing is captured once the turn ended or the person stopped it.
        if target.is_none() {
            self.end("target")?;
        }
        if self.took.is_some_and(|generation| {
            !target.as_ref().is_some_and(|now| now.generation == generation && now.paused)
        }) {
            self.took = None;
        }
        // The agent is paused then: only the person's own input is on its way.
        if self.took.is_some()
            && let Some(target) = &mut target
        {
            target.busy = false;
        }
        #[allow(unused_mut)]
        let mut told = json!({
            "target": target.as_ref().map(Target::json),
            "seen": self.seen,
            "can": { "preview": flags.preview && on, "manual": flags.manual, "follow": flags.follow, "stream": flags.stream },
        });
        #[cfg(windows)]
        if let Some(target) = target.as_ref().filter(|target| self.took == Some(target.generation))
            && let Some(feedback) = live::feedback(&self.session, target)
        {
            told["feedback"] = feedback;
        }
        if self.told.as_ref() == Some(&told) {
            return Ok(());
        }
        if let Some(watch) = &mut self.watch {
            watch.source.nudge();
        }
        self.told = Some(told.clone());
        self.send(told)
    }

    /// Pass a picture on, or end the view with the source's reason.
    fn show(&mut self, seen: Seen) -> Result<(), Gone> {
        let Some(watch) = &mut self.watch else { return Ok(()) };
        match seen {
            Seen::Picture { width, height, data } => {
                watch.shown = true;
                watch.credit = watch.credit.saturating_sub(1);
                if watch.credit > 0 {
                    watch.source.want();
                }
                let id = watch.id;
                self.send(json!({ "picture": { "watch": id, "width": width, "height": height, "data": data } }))
            }
            // A window the screen capture cannot show, such as one on another
            // desktop, still has pictures from the helper. A locked Mac has none.
            Seen::Ended(reason) if !watch.still && !watch.shown && reason != "hidden" => {
                let ask = watch.ask;
                watch.failed = Some(reason);
                self.look_with_helper(ask);
                Ok(())
            }
            Seen::Ended(reason) => {
                let reason = if watch.shown { reason } else { watch.failed.unwrap_or(reason) };
                self.end(reason)
            }
        }
    }

    fn look_with_helper(&mut self, ask: Ask) {
        let locked = self.pictures.map(|pictures| pictures.locked);
        let (seen, pictures) = mpsc::unbounded_channel();
        if let Some(watch) = &mut self.watch {
            watch.source = Box::new(stills(self.provider.clone(), ask, locked, seen));
            watch.seen = pictures;
            watch.still = true;
            watch.source.want();
        }
    }

    fn end(&mut self, reason: &str) -> Result<(), Gone> {
        let Some(watch) = self.watch.take() else { return Ok(()) };
        self.send(json!({ "ended": { "watch": watch.id, "reason": reason } }))
    }

    /// Carry out one message of the page. An unreadable one ends the channel.
    fn obey(&mut self, command: &Value) -> Result<(), Gone> {
        let Some((name, value)) = command.as_object().and_then(|command| command.iter().next()) else {
            return Err(Gone);
        };
        let number = |key: &str| value[key].as_u64().ok_or(Gone);
        let size = || {
            let edge = number("edge")?.clamp(EDGES.0, EDGES.1) as u32;
            Ok((edge, number("rate")?.clamp(RATES.0, RATES.1) as u32))
        };
        match name.as_str() {
            "watch" => {
                let (id, generation, (edge, rate)) = (number("id")?, number("generation")?, size()?);
                self.watch = None;
                self.open(id, generation, edge, rate)
            }
            "tune" => {
                let (id, (edge, rate)) = (number("id")?, size()?);
                if let Some(watch) = self.watch.as_mut().filter(|watch| watch.id == id) {
                    (watch.ask.edge, watch.ask.rate) = (edge, rate);
                    watch.source.tune(edge, rate);
                }
                Ok(())
            }
            "unwatch" => {
                let id = number("id")?;
                self.watch.take_if(|watch| watch.id == id);
                Ok(())
            }
            "taken" => {
                let id = number("id")?;
                if let Some(watch) = self.watch.as_mut().filter(|watch| watch.id == id && watch.credit < CREDIT) {
                    watch.credit += 1;
                    watch.source.want();
                }
                Ok(())
            }
            "do" => {
                let (n, generation) = (number("n")?, number("generation")?);
                let action = value["action"].as_str().ok_or(Gone)?;
                self.act(action, generation, value)?;
                self.seen = n;
                Ok(())
            }
            "input" => {
                let generation = number("generation")?;
                let input = Input::parse(&value["event"]).map_err(|_| Gone)?;
                self.input(generation, input)
            }
            _ => Err(Gone),
        }
    }

    fn open(&mut self, id: u64, generation: u64, edge: u32, rate: u32) -> Result<(), Gone> {
        let target = live::target(&self.session)
            .filter(|target| target.generation == generation && rollout().web_view && rollout().preview);
        let Some(target) = target else {
            return self.send(json!({ "ended": { "watch": id, "reason": "target" } }));
        };
        let ask = Ask { pid: target.pid, window_id: target.window_id, edge, rate };
        let (sender, seen) = mpsc::unbounded_channel();
        let locked = self.pictures.map(|pictures| pictures.locked);
        let (mut source, still): (Box<dyn Stream>, _) = match self.pictures {
            Some(pictures) => ((pictures.open)(ask, sender), false),
            None => (Box::new(stills(self.provider.clone(), ask, locked, sender)), true),
        };
        source.want();
        self.watch = Some(Watch { id, target, ask, source, seen, still, failed: None, credit: CREDIT, shown: false });
        Ok(())
    }

    /// Take over, give back, stop, or leave the window: the actions of the
    /// native view, for the window the person saw and no other.
    fn act(&mut self, action: &str, generation: u64, value: &Value) -> Result<(), Gone> {
        let Some(target) = live::target(&self.session).filter(|target| target.generation == generation) else {
            return Ok(());
        };
        let watched = self.watch.as_ref().is_some_and(|watch| watch.shown && watch.target.generation == generation);
        match action {
            // Input is bound only to a picture this page was sent.
            "frame" if watched => {
                let edge = |at: usize| value["size"][at].as_u64().and_then(|edge| u32::try_from(edge).ok()).ok_or(Gone);
                live::frame(&self.session, &target, edge(0)?, edge(1)?);
            }
            "take_over" if watched => {
                if live::take_over(&self.session, &target) {
                    self.took = Some(generation);
                }
            }
            "resume" => {
                live::resume(&self.session, &target);
            }
            "stop" => live::stop(&self.session, &target),
            "detach" => live::detach(&self.session, &target),
            "frame" | "take_over" => {}
            _ => return Err(Gone),
        }
        Ok(())
    }

    /// Input goes on only from the page that took over, to the window it
    /// shows, while that window is where the pictures showed it.
    fn input(&mut self, generation: u64, input: Input) -> Result<(), Gone> {
        if self.took != Some(generation) {
            return Ok(());
        }
        let Some(watch) = self.watch.as_mut().filter(|watch| watch.target.generation == generation) else {
            return Ok(());
        };
        if !watch.source.check() {
            return self.end("target");
        }
        if let Some(target) = live::target(&self.session)
            .filter(|now| now.generation == generation && now.paused && !now.input_failed)
        {
            live::input(&self.session, &target, input);
        }
        watch.source.nudge();
        Ok(())
    }
}

/// The next report of the open view's source. Waits forever without one.
async fn next(watch: &mut Option<Watch>) -> Seen {
    match watch {
        Some(watch) => match watch.seen.recv().await {
            Some(seen) => seen,
            None => Seen::Ended("capture"),
        },
        None => std::future::pending().await,
    }
}

/// Resume the agent once the page that took over stays away, unless the
/// takeover ended or someone drives the window from another view.
async fn give_back(session: String, generation: u64) {
    tokio::time::sleep(LEASE).await;
    if let Some(target) = live::target(&session)
        && target.generation == generation
        && target.paused
        && !live::driven(&session)
    {
        live::resume(&session, &target);
    }
}

/// Waits between two pictures of the helper while the window looks the same.
const RESTS: [Duration; 6] = [
    Duration::ZERO,
    Duration::from_millis(30),
    Duration::from_millis(60),
    Duration::from_millis(120),
    Duration::from_millis(250),
    Duration::from_millis(500),
];
/// Pictures in a row the helper may fail to take.
const FAILURES: u8 = 3;

/// Pictures the helper takes one after another: at once while the window
/// changes or gets input, and twice a second while it stays the same.
struct Stills {
    want: Arc<Notify>,
    changed: Arc<Notify>,
    ask: Arc<std::sync::Mutex<Ask>>,
    locked: Option<fn() -> bool>,
    task: tokio::task::JoinHandle<()>,
}

impl Stream for Stills {
    fn want(&mut self) {
        self.want.notify_one();
    }

    fn tune(&mut self, edge: u32, rate: u32) {
        let mut ask = self.ask.lock().unwrap();
        (ask.edge, ask.rate) = (edge, rate);
        drop(ask);
        self.changed.notify_one();
    }

    fn check(&self) -> bool {
        !self.locked.is_some_and(|locked| locked())
    }

    fn nudge(&mut self) {
        self.changed.notify_one();
    }
}

impl Drop for Stills {
    fn drop(&mut self) {
        self.task.abort();
    }
}

fn stills(
    provider: Weak<ComputerUse>,
    ask: Ask,
    locked: Option<fn() -> bool>,
    seen: Sink,
) -> Stills {
    let (want, changed) = (Arc::new(Notify::new()), Arc::new(Notify::new()));
    let ask = Arc::new(std::sync::Mutex::new(ask));
    let task = tokio::spawn(take_stills(provider, ask.clone(), locked, seen, want.clone(), changed.clone()));
    Stills { want, changed, ask, locked, task }
}

async fn take_stills(
    provider: Weak<ComputerUse>,
    ask: Arc<std::sync::Mutex<Ask>>,
    locked: Option<fn() -> bool>,
    seen: Sink,
    want: Arc<Notify>,
    changed: Arc<Notify>,
) {
    let (mut last, mut same, mut failures) = (None, 0, 0);
    loop {
        want.notified().await;
        loop {
            if locked.is_some_and(|locked| locked()) {
                let _ = seen.send(Seen::Ended("hidden"));
                return;
            }
            let Some(provider) = provider.upgrade() else { return };
            let now = *ask.lock().unwrap();
            let started = Instant::now();
            let picture = still(&provider, now).await;
            drop(provider);
            match picture {
                Ok((width, height, data)) => {
                    failures = 0;
                    let mut hasher = DefaultHasher::new();
                    (width, height, &data).hash(&mut hasher);
                    let look = Some(hasher.finish());
                    if std::mem::replace(&mut last, look) != look {
                        same = 0;
                        if seen.send(Seen::Picture { width, height, data }).is_err() {
                            return;
                        }
                        let least = Duration::from_millis(1000 / u64::from(now.rate));
                        tokio::time::sleep(least.saturating_sub(started.elapsed())).await;
                        break;
                    }
                    same = (same + 1).min(RESTS.len() - 1);
                }
                Err(_) => {
                    failures += 1;
                    if failures == FAILURES {
                        let _ = seen.send(Seen::Ended("capture"));
                        return;
                    }
                    same = RESTS.len() - 1;
                }
            }
            tokio::select! {
                () = tokio::time::sleep(RESTS[same]) => {}
                () = changed.notified() => same = 0,
            }
        }
    }
}

async fn still(provider: &ComputerUse, ask: Ask) -> Result<(u32, u32, String), String> {
    let request = json!({ "method": if cfg!(windows) { "preview" } else { "call" }, "tool": "get_window_state", "arguments": {
        "session": SESSION,
        "pid": ask.pid,
        "window_id": ask.window_id,
        "include_screenshot": true,
        "include_accessibility_tree": false,
        "screenshot_format": "jpeg",
        "max_dimension": ask.edge.min(STILL_EDGE),
    } });
    let mut answer = provider.helper.request(request).await?;
    let edge = |key: &str| answer["structuredContent"][key].as_u64().and_then(|edge| u32::try_from(edge).ok());
    let size = edge("screenshot_width").zip(edge("screenshot_height"));
    let data = answer["content"]
        .as_array_mut()
        .and_then(|blocks| blocks.iter_mut().find(|block| block["type"] == "image"))
        .and_then(|block| match block["data"].take() {
            Value::String(data) => Some(data),
            _ => None,
        });
    let ((width, height), data) = size.zip(data).ok_or("The window has no picture now.")?;
    Ok((width, height, data))
}
