//! One reading at a time (oracle `reader.ts`, rc.3). A reply's segments are requested one by one, each only when little
//! of the received audio is still unplayed, so stopping early leaves the later segments unsynthesized. The audition of
//! a voice plays through the same output and replaces a reading in progress, as a reading replaces it.

use std::cell::RefCell;
use std::rc::Rc;

use futures::StreamExt;
use futures::future::{AbortHandle, Abortable, LocalBoxFuture};
use futures::stream::LocalBoxStream;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Synthesis failure classes that may pass, after which the reading continues from the failed segment.
const PASSING: [&str; 4] = ["rate-limited", "service-unavailable", "timeout", "service-error"];
/// Slack added to a wait for queued audio, in milliseconds, so the wake lands after the audio clock passed the mark.
const SLACK_MS: f64 = 20.0;

/// One finalized assistant message.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Target {
    pub session_id: String,
    pub message_id: String,
}

/// One segment's UTF-16 range in the plan's speech text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub(crate) struct Segment {
    pub start: usize,
    pub end: usize,
}

/// How to read one message (oracle `ReadingPlan`).
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Plan {
    pub seq: u64,
    pub segments: Vec<Segment>,
    pub dispatch_below_ms: f64,
    pub sample_rate: u32,
    pub voice: String,
}

/// A failed call: the Remote error, or `None` when the connection failed before the Host answered.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Failure {
    pub remote: Option<Value>,
}

/// Loading from the click until sound, playing while received audio is left to play.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Phase {
    Loading,
    Playing,
}

/// A reading notice: `no-text`, `failed`, or a synthesis failure code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Notice {
    pub target: Option<Target>,
    pub seq: u64,
    pub kind: String,
}

/// What the action row, the notice, and the voice preference show (oracle `ReaderState`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ReaderState {
    pub reading: Option<(Target, Phase)>,
    pub notice: Option<Notice>,
    pub sample: Option<(String, Phase)>,
    pub sample_notice: Option<Notice>,
}

/// Gapless playback of PCM chunks in arrival order.
pub(crate) trait Player {
    /// Queue whole 16-bit little-endian mono samples behind the audio already queued.
    fn enqueue(&mut self, pcm: &[u8], sample_rate: u32);
    /// Seconds of queued audio not yet played.
    fn buffered_seconds(&self) -> f64;
    /// Silence the queue and release the audio device.
    fn close(&mut self);
}

/// Host calls, audio output, time and the executor a reader drives (oracle `ReaderPorts`).
pub(crate) trait Ports {
    fn plan(&self, target: &Target) -> LocalBoxFuture<'static, Result<Plan, Failure>>;
    /// One planned segment as PCM frames; dropping the stream ends the request.
    fn synthesize(&self, request: Value) -> LocalBoxStream<'static, Result<Vec<u8>, Failure>>;
    /// The audition of one voice as PCM frames; dropping the stream ends the request.
    fn sample(&self, voice: &str, language: &str) -> LocalBoxStream<'static, Result<Vec<u8>, Failure>>;
    /// Called while the click that starts a reading or an audition is being handled, so the browser lets output start.
    fn player(&self) -> Box<dyn Player>;
    fn sleep(&self, ms: f64) -> LocalBoxFuture<'static, ()>;
    fn spawn(&self, task: LocalBoxFuture<'static, ()>);
}

#[derive(Clone, Debug, PartialEq)]
enum Subject {
    Message(Target),
    Sample(String),
}

struct Run {
    id: u64,
    subject: Subject,
    abort: AbortHandle,
    player: Rc<RefCell<Box<dyn Player>>>,
    /// Wakes when the queued audio should have run out.
    drain: Option<AbortHandle>,
    /// Set once nothing more will be queued, so running out of audio is the end and not a wait.
    closing: bool,
}

#[derive(Clone)]
struct Kept {
    target: Target,
    plan: Plan,
    next: usize,
}

struct Inner {
    ports: Rc<dyn Ports>,
    state: ReaderState,
    current: Option<Run>,
    kept: Option<Kept>,
    runs: u64,
    notices: u64,
    changed: Option<Rc<dyn Fn()>>,
}

/// Classify a failed plan, segment, or audition. A lost connection and an unclassified synthesis failure may pass; a
/// refused message, range, or voice stays refused for the same plan.
pub(crate) fn failure_of(failure: &Failure) -> (String, bool) {
    let Some(remote) = &failure.remote else { return ("failed".into(), true) };
    if remote.get("code").and_then(Value::as_str) != Some("readAloud/synthesis-failed") {
        return ("failed".into(), false);
    }
    match remote.pointer("/details/code").and_then(Value::as_str) {
        None => ("failed".into(), true),
        Some(code) => (code.to_owned(), PASSING.contains(&code)),
    }
}

/// Reading state and its pacing loop, shared by every action row and the voice preference.
#[derive(Clone)]
pub(crate) struct Reader(Rc<RefCell<Inner>>);

impl Reader {
    pub(crate) fn new(ports: Rc<dyn Ports>) -> Self {
        Self(Rc::new(RefCell::new(Inner {
            ports,
            state: ReaderState::default(),
            current: None,
            kept: None,
            runs: 0,
            notices: 0,
            changed: None,
        })))
    }

    /// Called after every state change.
    pub(crate) fn on_change(&self, changed: Rc<dyn Fn()>) {
        self.0.borrow_mut().changed = Some(changed);
    }

    pub(crate) fn state(&self) -> ReaderState {
        self.0.borrow().state.clone()
    }

    fn set(&self, update: impl FnOnce(&mut ReaderState)) {
        let changed = {
            let mut inner = self.0.borrow_mut();
            let before = inner.state.clone();
            update(&mut inner.state);
            (inner.state != before).then(|| inner.changed.clone()).flatten()
        };
        if let Some(changed) = changed {
            changed();
        }
    }

    fn is_current(&self, id: u64) -> bool {
        self.0.borrow().current.as_ref().is_some_and(|run| run.id == id)
    }

    /// Stop the reading of this message, or start reading it and stop any other reading or audition. A message whose
    /// reading a passing failure interrupted continues at the failed segment.
    pub(crate) fn toggle(&self, target: Target) {
        let active = self.0.borrow().current.as_ref().map(|run| run.subject.clone());
        self.stop();
        if active == Some(Subject::Message(target.clone())) {
            return;
        }
        let kept = {
            let mut inner = self.0.borrow_mut();
            let kept = inner.kept.take().filter(|kept| kept.target == target);
            kept
        };
        let (id, player) = self.begin(Subject::Message(target.clone()));
        self.set(|state| {
            state.reading = Some((target.clone(), Phase::Loading));
            state.notice = None;
        });
        let this = self.clone();
        self.run(id, async move { this.read(id, player, target, kept).await });
    }

    /// Stop the audition of this voice, or start it and stop any reading or other audition.
    pub(crate) fn toggle_sample(&self, voice: String, language: String, sample_rate: u32) {
        let active = self.0.borrow().current.as_ref().map(|run| run.subject.clone());
        self.stop();
        if active == Some(Subject::Sample(voice.clone())) {
            return;
        }
        let (id, player) = self.begin(Subject::Sample(voice.clone()));
        self.set(|state| {
            state.sample = Some((voice.clone(), Phase::Loading));
            state.sample_notice = None;
        });
        let this = self.clone();
        self.run(id, async move { this.audition(id, player, voice, language, sample_rate).await });
    }

    /// Stop the audition in progress; a reading continues.
    pub(crate) fn stop_sample(&self) {
        let sampling = matches!(self.0.borrow().current.as_ref().map(|run| &run.subject), Some(Subject::Sample(_)));
        if sampling {
            self.stop();
        }
    }

    /// Drop everything that belongs to a Session the user left: its reading, its interrupted reading, and its notice.
    pub(crate) fn leave(&self, session_id: &str) {
        let reading = matches!(
            self.0.borrow().current.as_ref().map(|run| &run.subject),
            Some(Subject::Message(target)) if target.session_id == session_id
        );
        if reading {
            self.stop();
        }
        {
            let mut inner = self.0.borrow_mut();
            if inner.kept.as_ref().is_some_and(|kept| kept.target.session_id == session_id) {
                inner.kept = None;
            }
        }
        self.set(|state| {
            if state
                .notice
                .as_ref()
                .and_then(|notice| notice.target.as_ref())
                .is_some_and(|t| t.session_id == session_id)
            {
                state.notice = None;
            }
        });
    }

    /// Retire a notice once it was shown; a newer notice stays.
    pub(crate) fn dismiss_notice(&self, seq: u64) {
        self.set(|state| {
            if state.notice.as_ref().is_some_and(|notice| notice.seq == seq) {
                state.notice = None;
            }
        });
    }

    /// Retire an audition failure once it was shown; a newer one stays.
    pub(crate) fn dismiss_sample_notice(&self, seq: u64) {
        self.set(|state| {
            if state.sample_notice.as_ref().is_some_and(|notice| notice.seq == seq) {
                state.sample_notice = None;
            }
        });
    }

    /// Stop the reading or audition in progress and forget an interrupted reading.
    pub(crate) fn dispose(&self) {
        self.stop();
        self.0.borrow_mut().kept = None;
    }

    fn begin(&self, subject: Subject) -> (u64, Rc<RefCell<Box<dyn Player>>>) {
        let mut inner = self.0.borrow_mut();
        inner.runs += 1;
        let id = inner.runs;
        let player = Rc::new(RefCell::new(inner.ports.player()));
        let (abort, _) = AbortHandle::new_pair();
        inner.current = Some(Run { id, subject, abort, player: player.clone(), drain: None, closing: false });
        (id, player)
    }

    /// Run the loop of run `id` until it ends or the run is released.
    fn run(&self, id: u64, task: impl std::future::Future<Output = ()> + 'static) {
        let (abort, registration) = AbortHandle::new_pair();
        let ports = {
            let mut inner = self.0.borrow_mut();
            match inner.current.as_mut() {
                Some(run) if run.id == id => run.abort = abort,
                _ => return,
            }
            inner.ports.clone()
        };
        ports.spawn(Box::pin(async move {
            let _ = Abortable::new(task, registration).await;
        }));
    }

    fn stop(&self) {
        let stopped = self.release();
        if stopped {
            self.set(|state| {
                state.reading = None;
                state.sample = None;
            });
        }
    }

    /// End the run's requests, timers, and audio; pending steps of its loop then find another current run.
    fn release(&self) -> bool {
        let Some(run) = self.0.borrow_mut().current.take() else { return false };
        run.abort.abort();
        if let Some(drain) = run.drain {
            drain.abort();
        }
        run.player.borrow_mut().close();
        true
    }

    fn finish(&self, id: u64, kind: Option<String>) {
        let subject = match self.0.borrow().current.as_ref() {
            Some(run) if run.id == id => run.subject.clone(),
            _ => return,
        };
        // `release` aborts the loop this runs in, so the state change comes first.
        let seq = {
            let mut inner = self.0.borrow_mut();
            kind.as_ref().map(|_| {
                inner.notices += 1;
                inner.notices
            })
        };
        let notice = |target| kind.clone().zip(seq).map(|(kind, seq)| Notice { target, seq, kind });
        let (abort, drain, player) = {
            let mut inner = self.0.borrow_mut();
            let run = inner.current.take().expect("current run");
            (run.abort, run.drain, run.player)
        };
        if let Some(drain) = drain {
            drain.abort();
        }
        player.borrow_mut().close();
        match subject {
            Subject::Message(target) => self.set(|state| {
                state.reading = None;
                state.notice = notice(Some(target));
            }),
            Subject::Sample(_) => self.set(|state| {
                state.sample = None;
                state.sample_notice = notice(None);
            }),
        }
        abort.abort();
    }

    async fn read(&self, id: u64, player: Rc<RefCell<Box<dyn Player>>>, target: Target, kept: Option<Kept>) {
        let ports = self.0.borrow().ports.clone();
        let mut plan = kept.as_ref().map(|kept| kept.plan.clone());
        let mut next = kept.map_or(0, |kept| kept.next);
        let mut failure = None;
        let result: Result<(), Failure> = async {
            let plan = match &plan {
                Some(plan) => plan.clone(),
                None => {
                    let planned = ports.plan(&target).await?;
                    plan = Some(planned.clone());
                    planned
                }
            };
            if plan.segments.is_empty() {
                failure = Some("no-text".to_owned());
            }
            for segment in plan.segments.iter().skip(next) {
                self.played_down_to(id, &player, plan.dispatch_below_ms).await;
                if !self.is_current(id) {
                    return Ok(());
                }
                let request = serde_json::json!({
                    "sessionId": target.session_id,
                    "messageId": target.message_id,
                    "seq": plan.seq,
                    "voice": plan.voice,
                    "start": segment.start,
                    "end": segment.end,
                });
                if !self.receive(id, &player, ports.synthesize(request), plan.sample_rate).await? {
                    return Ok(());
                }
                // Counted only once the segment was received in full, so a failure leaves `next` at the failed segment.
                next += 1;
            }
            Ok(())
        }
        .await;
        if !self.is_current(id) {
            return;
        }
        if let Err(error) = result {
            let (kind, passing) = failure_of(&error);
            failure = Some(kind);
            if let (Some(plan), true) = (plan, passing) {
                self.0.borrow_mut().kept = Some(Kept { target, plan, next });
            }
        }
        self.end(id, &player, failure).await;
    }

    async fn audition(
        &self,
        id: u64,
        player: Rc<RefCell<Box<dyn Player>>>,
        voice: String,
        language: String,
        sample_rate: u32,
    ) {
        let ports = self.0.borrow().ports.clone();
        let mut failure = None;
        match self.receive(id, &player, ports.sample(&voice, &language), sample_rate).await {
            Ok(false) => return,
            Ok(true) => {}
            Err(error) => {
                if !self.is_current(id) {
                    return;
                }
                failure = Some(failure_of(&error).0);
            }
        }
        self.end(id, &player, failure).await;
    }

    /// Queue one stream's audio; `Ok(false)` once the run stopped while the stream was still arriving.
    async fn receive(
        &self,
        id: u64,
        player: &Rc<RefCell<Box<dyn Player>>>,
        mut frames: LocalBoxStream<'static, Result<Vec<u8>, Failure>>,
        sample_rate: u32,
    ) -> Result<bool, Failure> {
        while let Some(frame) = frames.next().await {
            let pcm = frame?;
            if !self.is_current(id) {
                return Ok(false);
            }
            player.borrow_mut().enqueue(&pcm, sample_rate);
            self.audible(id, player);
        }
        Ok(true)
    }

    /// Audio already received plays to its end before the run ends, also after a failure.
    async fn end(&self, id: u64, player: &Rc<RefCell<Box<dyn Player>>>, failure: Option<String>) {
        if let Some(run) = self.0.borrow_mut().current.as_mut().filter(|run| run.id == id) {
            run.closing = true;
        }
        self.played_down_to(id, player, 0.0).await;
        if self.is_current(id) {
            self.finish(id, failure);
        }
    }

    /// Wait until at most `ms` of queued audio is unplayed, or until the run stops.
    async fn played_down_to(&self, id: u64, player: &Rc<RefCell<Box<dyn Player>>>, ms: f64) {
        loop {
            let excess = player.borrow().buffered_seconds() * 1000.0 - ms;
            if !self.is_current(id) || excess <= 0.0 {
                return;
            }
            let sleep = self.0.borrow().ports.sleep(excess + SLACK_MS);
            sleep.await;
        }
    }

    /// Audio was queued: the run is audible until the queue runs out while more audio is still expected.
    fn audible(&self, id: u64, player: &Rc<RefCell<Box<dyn Player>>>) {
        self.phase(id, Phase::Playing);
        let ports = {
            let mut inner = self.0.borrow_mut();
            if let Some(drain) = inner.current.as_mut().filter(|run| run.id == id).and_then(|run| run.drain.take()) {
                drain.abort();
            }
            inner.ports.clone()
        };
        let (drain, registration) = AbortHandle::new_pair();
        match self.0.borrow_mut().current.as_mut() {
            Some(run) if run.id == id => run.drain = Some(drain),
            _ => return,
        }
        let this = self.clone();
        let player = player.clone();
        let sleeper = ports.clone();
        ports.spawn(Box::pin(async move {
            let check = async move {
                loop {
                    let left = player.borrow().buffered_seconds() * 1000.0;
                    sleeper.sleep(left + SLACK_MS).await;
                    let closing = match this.0.borrow().current.as_ref() {
                        Some(run) if run.id == id => run.closing,
                        _ => return,
                    };
                    if closing {
                        return;
                    }
                    if player.borrow().buffered_seconds() <= 0.0 {
                        this.phase(id, Phase::Loading);
                        return;
                    }
                }
            };
            let _ = Abortable::new(check, registration).await;
        }));
    }

    fn phase(&self, id: u64, phase: Phase) {
        let subject = match self.0.borrow().current.as_ref() {
            Some(run) if run.id == id => run.subject.clone(),
            _ => return,
        };
        self.set(|state| match subject {
            Subject::Message(target) => state.reading = Some((target, phase)),
            Subject::Sample(voice) => state.sample = Some((voice, phase)),
        });
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use futures::channel::oneshot;
    use futures::executor::LocalPool;
    use futures::task::LocalSpawnExt;
    use serde_json::json;

    use super::*;

    /// A clock tests move by hand; sleeps resolve once it passes their deadline.
    #[derive(Default)]
    struct Clock {
        now: Cell<f64>,
        sleepers: RefCell<Vec<(f64, oneshot::Sender<()>)>>,
    }

    impl Clock {
        fn advance(&self, ms: f64) {
            self.now.set(self.now.get() + ms);
            let now = self.now.get();
            let mut sleepers = self.sleepers.borrow_mut();
            let (due, waiting): (Vec<_>, Vec<_>) = sleepers.drain(..).partition(|(at, _)| *at <= now);
            *sleepers = waiting;
            for (_, wake) in due {
                let _ = wake.send(());
            }
        }
    }

    /// Plays one sample per millisecond against the clock.
    struct FakePlayer {
        clock: Rc<Clock>,
        end: f64,
        closed: Rc<Cell<bool>>,
    }

    impl Player for FakePlayer {
        fn enqueue(&mut self, pcm: &[u8], _sample_rate: u32) {
            self.end = self.end.max(self.clock.now.get()) + (pcm.len() / 2) as f64;
        }

        fn buffered_seconds(&self) -> f64 {
            if self.closed.get() { 0.0 } else { (self.end - self.clock.now.get()).max(0.0) / 1000.0 }
        }

        fn close(&mut self) {
            self.closed.set(true);
        }
    }

    type Script = Vec<Result<Vec<u8>, Failure>>;

    struct FakePorts {
        clock: Rc<Clock>,
        spawner: futures::executor::LocalSpawner,
        plans: Cell<usize>,
        plan: RefCell<Result<Plan, Failure>>,
        requests: RefCell<Vec<Value>>,
        /// Answers for each segment request in turn; missing answers stay pending.
        answers: RefCell<std::collections::VecDeque<Script>>,
        players_closed: RefCell<Vec<Rc<Cell<bool>>>>,
    }

    impl Ports for FakePorts {
        fn plan(&self, _target: &Target) -> LocalBoxFuture<'static, Result<Plan, Failure>> {
            self.plans.set(self.plans.get() + 1);
            let plan = self.plan.borrow().clone();
            Box::pin(async move { plan })
        }

        fn synthesize(&self, request: Value) -> LocalBoxStream<'static, Result<Vec<u8>, Failure>> {
            self.requests.borrow_mut().push(request);
            match self.answers.borrow_mut().pop_front() {
                Some(script) => futures::stream::iter(script).boxed_local(),
                None => futures::stream::pending().boxed_local(),
            }
        }

        fn sample(&self, voice: &str, language: &str) -> LocalBoxStream<'static, Result<Vec<u8>, Failure>> {
            self.requests.borrow_mut().push(json!({ "voice": voice, "language": language }));
            match self.answers.borrow_mut().pop_front() {
                Some(script) => futures::stream::iter(script).boxed_local(),
                None => futures::stream::pending().boxed_local(),
            }
        }

        fn player(&self) -> Box<dyn Player> {
            let closed = Rc::new(Cell::new(false));
            self.players_closed.borrow_mut().push(closed.clone());
            Box::new(FakePlayer { clock: self.clock.clone(), end: 0.0, closed })
        }

        fn sleep(&self, ms: f64) -> LocalBoxFuture<'static, ()> {
            let (wake, wait) = oneshot::channel();
            self.clock.sleepers.borrow_mut().push((self.clock.now.get() + ms, wake));
            Box::pin(async move {
                let _ = wait.await;
            })
        }

        fn spawn(&self, task: LocalBoxFuture<'static, ()>) {
            self.spawner.spawn_local(task).unwrap();
        }
    }

    fn audio(ms: usize) -> Vec<u8> {
        vec![0; ms * 2]
    }

    fn plan(segments: usize) -> Plan {
        Plan {
            seq: 7,
            segments: (0..segments).map(|index| Segment { start: index * 10, end: index * 10 + 10 }).collect(),
            dispatch_below_ms: 1_000.0,
            sample_rate: 24_000,
            voice: "stella".into(),
        }
    }

    fn setup(plan: Result<Plan, Failure>, answers: Vec<Script>) -> (LocalPool, Rc<FakePorts>, Reader) {
        let pool = LocalPool::new();
        let ports = Rc::new(FakePorts {
            clock: Rc::new(Clock::default()),
            spawner: pool.spawner(),
            plans: Cell::new(0),
            plan: RefCell::new(plan),
            requests: RefCell::default(),
            answers: RefCell::new(answers.into()),
            players_closed: RefCell::default(),
        });
        let reader = Reader::new(ports.clone());
        (pool, ports, reader)
    }

    fn target() -> Target {
        Target { session_id: "s".into(), message_id: "m".into() }
    }

    fn synthesis_failed(code: Option<&str>) -> Failure {
        let details = code.map_or(json!({ "reason": "x" }), |code| json!({ "reason": "x", "code": code }));
        Failure { remote: Some(json!({ "code": "readAloud/synthesis-failed", "message": "x", "details": details })) }
    }

    #[test]
    fn the_next_segment_waits_until_little_audio_is_left() {
        let (mut pool, ports, reader) = setup(Ok(plan(2)), vec![vec![Ok(audio(3_000))], vec![Ok(audio(500))]]);
        reader.toggle(target());
        pool.run_until_stalled();
        assert_eq!(ports.requests.borrow().len(), 1);
        assert_eq!(reader.state().reading, Some((target(), Phase::Playing)));
        ports.clock.advance(1_900.0);
        pool.run_until_stalled();
        assert_eq!(ports.requests.borrow().len(), 1, "2.0 s of audio is still more than the 1 s threshold");
        ports.clock.advance(200.0);
        pool.run_until_stalled();
        assert_eq!(ports.requests.borrow().len(), 2);
        assert_eq!(
            ports.requests.borrow()[1],
            json!({"sessionId": "s", "messageId": "m", "seq": 7, "voice": "stella", "start": 10, "end": 20})
        );
        ports.clock.advance(5_000.0);
        pool.run_until_stalled();
        assert_eq!(reader.state(), ReaderState::default(), "the reading finishes once its audio played out");
    }

    #[test]
    fn stopping_early_leaves_later_segments_unrequested() {
        let (mut pool, ports, reader) = setup(Ok(plan(3)), vec![vec![Ok(audio(3_000))]]);
        reader.toggle(target());
        pool.run_until_stalled();
        reader.toggle(target());
        pool.run_until_stalled();
        ports.clock.advance(10_000.0);
        pool.run_until_stalled();
        assert_eq!(ports.requests.borrow().len(), 1);
        assert_eq!(reader.state(), ReaderState::default());
        assert!(ports.players_closed.borrow()[0].get(), "stopping releases the output");
    }

    #[test]
    fn a_passing_failure_resumes_at_the_failed_segment_without_planning_again() {
        let (mut pool, ports, reader) =
            setup(Ok(plan(2)), vec![vec![Ok(audio(100))], vec![Err(synthesis_failed(Some("rate-limited")))]]);
        reader.toggle(target());
        pool.run_until_stalled();
        ports.clock.advance(200.0);
        pool.run_until_stalled();
        let state = reader.state();
        assert_eq!(state.reading, None);
        assert_eq!(state.notice.as_ref().map(|notice| notice.kind.as_str()), Some("rate-limited"));
        ports.answers.borrow_mut().push_back(vec![Ok(audio(100))]);
        reader.toggle(target());
        pool.run_until_stalled();
        assert_eq!(ports.plans.get(), 1, "the kept plan is reused");
        assert_eq!(ports.requests.borrow()[2]["start"], 10, "it continues at the failed segment");
        assert_eq!(reader.state().notice, None, "a new reading clears the notice");
    }

    #[test]
    fn a_refused_request_keeps_nothing() {
        let refused = Failure {
            remote: Some(
                json!({"code": "readAloud/stale-plan", "message": "x", "details": {"reason": "range-mismatch"}}),
            ),
        };
        let (mut pool, ports, reader) = setup(Ok(plan(1)), vec![vec![Err(refused)]]);
        reader.toggle(target());
        pool.run_until_stalled();
        assert_eq!(reader.state().notice.map(|notice| notice.kind), Some("failed".into()));
        ports.answers.borrow_mut().push_back(vec![Ok(audio(10))]);
        reader.toggle(target());
        pool.run_until_stalled();
        assert_eq!(ports.plans.get(), 2, "a refused plan is planned again");
    }

    /// The keys `readAloud/plan` answers with, as the backend's logged-reply test pins them.
    #[test]
    fn plans_decode_as_the_host_sends_them() {
        let plan: Plan = serde_json::from_value(json!({
            "seq": 3, "segments": [{"start": 0, "end": 38}], "dispatchBelowMs": 1500,
            "sampleRate": 24000, "voice": "stella"
        }))
        .unwrap();
        assert_eq!(plan.segments, [Segment { start: 0, end: 38 }]);
        assert_eq!((plan.seq, plan.sample_rate, plan.dispatch_below_ms), (3, 24_000, 1_500.0));
    }

    #[test]
    fn failures_classify_as_the_oracle_does() {
        assert_eq!(failure_of(&Failure { remote: None }), ("failed".into(), true));
        assert_eq!(failure_of(&synthesis_failed(None)), ("failed".into(), true));
        assert_eq!(failure_of(&synthesis_failed(Some("timeout"))), ("timeout".into(), true));
        assert_eq!(failure_of(&synthesis_failed(Some("quota-exceeded"))), ("quota-exceeded".into(), false));
        let not_found = Failure { remote: Some(json!({"code": "readAloud/message-not-found", "details": {}})) };
        assert_eq!(failure_of(&not_found), ("failed".into(), false));
    }

    #[test]
    fn an_empty_plan_reports_no_text_and_a_sample_replaces_a_reading() {
        let (mut pool, ports, reader) = setup(Ok(plan(0)), vec![]);
        reader.toggle(target());
        pool.run_until_stalled();
        assert_eq!(reader.state().notice.map(|notice| notice.kind), Some("no-text".into()));

        let (mut pool, ports2, reader2) = setup(Ok(plan(2)), vec![vec![Ok(audio(3_000))]]);
        reader2.toggle(target());
        pool.run_until_stalled();
        reader2.toggle_sample("tide".into(), "en".into(), 24_000);
        pool.run_until_stalled();
        let state = reader2.state();
        assert_eq!(state.reading, None);
        assert_eq!(state.sample, Some(("tide".into(), Phase::Loading)));
        assert_eq!(ports2.requests.borrow()[1], json!({"voice": "tide", "language": "en"}));
        reader2.leave("s");
        assert!(reader2.state().sample.is_some(), "leaving a Session keeps an audition");
        reader2.stop_sample();
        assert_eq!(reader2.state(), ReaderState::default());
        drop(ports);
    }

    #[test]
    fn audio_runs_dry_while_waiting_for_more_shows_loading_again() {
        let (mut pool, ports, reader) = setup(Ok(plan(2)), vec![vec![Ok(audio(100))]]);
        reader.toggle(target());
        pool.run_until_stalled();
        assert_eq!(reader.state().reading.map(|(_, phase)| phase), Some(Phase::Playing));
        ports.clock.advance(150.0);
        pool.run_until_stalled();
        assert_eq!(reader.state().reading.map(|(_, phase)| phase), Some(Phase::Loading));
        reader.leave("s");
        assert_eq!(reader.state(), ReaderState::default());
    }
}
