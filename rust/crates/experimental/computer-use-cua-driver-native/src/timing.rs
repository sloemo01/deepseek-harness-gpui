//! Where the time of the agent's computer-use calls goes, and how the calls
//! end, for each tool and model.
//!
//! What is kept is a catalog tool name, the model's id, durations and counts:
//! never arguments, application or window names, typed text or results. It
//! stays on this Mac, in one small file of [`Board`] and in this process.
use std::cell::RefCell;
use std::collections::{BTreeMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use dsh_core_tools::units::u022b::HarnessError;
use dsh_prelude::serde_json::{self, Map, Value, json};
use dsh_prelude::tokio;

/// Most recent samples kept for percentiles.
const KEPT: usize = 256;

static SAMPLES: LazyLock<Mutex<VecDeque<Sample>>> = LazyLock::new(Mutex::default);

/// One part of a call. `Helper` is the wait for the helper program over all
/// requests of the call, so it includes the parts the helper does itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    FindApp,
    WindowsBefore,
    WindowsAfter,
    Action,
    Read,
    Helper,
    /// In the helper: the picture taken, the controls walked, the picture
    /// scaled down and encoded.
    Capture,
    Tree,
    Scale,
    Encode,
    /// In DSH: the numbers drawn on the picture, that picture encoded, and
    /// the text recognized on it.
    Marks,
    MarksEncode,
    Text,
}

impl Stage {
    const ALL: [(Self, &'static str); 13] = [
        (Self::FindApp, "find_app"),
        (Self::WindowsBefore, "windows_before"),
        (Self::WindowsAfter, "windows_after"),
        (Self::Action, "action"),
        (Self::Read, "read"),
        (Self::Helper, "helper"),
        (Self::Capture, "capture"),
        (Self::Tree, "tree"),
        (Self::Scale, "scale"),
        (Self::Encode, "encode"),
        (Self::Marks, "marks"),
        (Self::MarksEncode, "marks_encode"),
        (Self::Text, "text"),
    ];
}

/// How often a stage ran, and for how long together.
pub type Taken = (u32, Duration);

/// The stages of one call.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stages([Taken; Stage::ALL.len()]);

impl Stages {
    pub fn get(&self, stage: Stage) -> Taken {
        self.0[stage as usize]
    }

    fn add(&mut self, stage: Stage, took: Duration) {
        let taken = &mut self.0[stage as usize];
        *taken = (taken.0 + 1, taken.1 + took);
    }
}

/// How a call ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Done,
    /// Nothing of it was sent: DSH, a person or its arguments refused it.
    Refused,
    Failed,
    /// The person pressed Stop.
    Stopped,
}

/// One finished call.
#[derive(Clone, Debug, PartialEq)]
pub struct Sample {
    pub tool: &'static str,
    /// Waiting for a dispatch slot, including a manual takeover pause.
    pub queued: Duration,
    /// Waiting for the user to answer an access or foreground question.
    pub asked: Duration,
    /// From a ready, authorized command to the driver's answer.
    pub run: Duration,
    pub outcome: Outcome,
    /// DSH compared before and after, and saw no difference.
    pub unchanged: bool,
    pub stages: Stages,
}

/// What a call notes while it runs.
#[derive(Default)]
struct Notes {
    stages: Stages,
    unchanged: bool,
}

tokio::task_local! {
    static CALL: RefCell<Notes>;
}

/// Run one call, collecting the stages noted inside it.
pub(crate) fn scope<F: Future>(call: F) -> impl Future<Output = F::Output> {
    CALL.scope(RefCell::default(), call)
}

fn note(change: impl FnOnce(&mut Notes)) {
    // Work outside a call, such as the permission page's, is not timed.
    _ = CALL.try_with(|notes| change(&mut notes.borrow_mut()));
}

/// Time `work` as `stage` of the current call.
pub(crate) async fn stage<T>(stage: Stage, work: impl Future<Output = T>) -> T {
    let started = Instant::now();
    let output = work.await;
    add(stage, started.elapsed());
    output
}

pub(crate) fn add(stage: Stage, took: Duration) {
    note(|notes| notes.stages.add(stage, took));
}

/// Add the stages the helper timed inside one request.
pub(crate) fn from_helper(answer: &Value) {
    for row in answer["dsh_stages"].as_array().into_iter().flatten() {
        let stage = Stage::ALL.iter().find(|(_, name)| row[0] == *name);
        if let (Some((stage, _)), Some(took)) = (stage, row[1].as_u64()) {
            add(*stage, Duration::from_micros(took));
        }
    }
}

/// Note that the current call changed nothing DSH can see.
pub(crate) fn unchanged() {
    note(|notes| notes.unchanged = true);
}

/// Marks taken during one call. Questions are timed apart from the run so a
/// slow answer from the user never counts as dispatch latency. A clock that is
/// dropped without [`Self::finish`] records a stopped call.
pub(crate) struct Clock<'a> {
    tool: &'static str,
    /// The chat, only to tell which call came after which; never kept.
    session: String,
    model: String,
    board: &'a Board,
    start: Instant,
    queued: Duration,
    asked: Duration,
    ready: Option<Instant>,
    finished: bool,
}

impl<'a> Clock<'a> {
    pub(crate) fn start(
        tool: &'static str,
        session: String,
        model: String,
        board: &'a Board,
    ) -> Self {
        Self {
            tool,
            session,
            model,
            board,
            start: Instant::now(),
            queued: Duration::ZERO,
            asked: Duration::ZERO,
            ready: None,
            finished: false,
        }
    }

    pub(crate) fn entered(&mut self) {
        self.queued = self.start.elapsed();
    }

    /// Time an awaited question and exclude it from the run.
    pub(crate) async fn asking<T>(&mut self, question: impl Future<Output = T>) -> T {
        let started = Instant::now();
        let answer = question.await;
        self.asked += started.elapsed();
        answer
    }

    /// The call may act now; what fails from here on is not a refusal.
    pub(crate) fn ready(&mut self) {
        self.ready = Some(Instant::now());
    }

    pub(crate) fn finish(mut self, error: Option<&HarnessError>) {
        if crate::interrupt::now() {
            return self.record(Outcome::Stopped);
        }
        let tried = self.ready.is_some()
            && error.is_none_or(|error| {
                [
                    crate::provider::DRIVER_FAILED,
                    crate::provider::INVALID_RESULT,
                ]
                .contains(&error.code.as_deref().unwrap_or_default())
            });
        self.record(match error {
            None => Outcome::Done,
            Some(_) if tried => Outcome::Failed,
            Some(_) => Outcome::Refused,
        });
    }

    fn record(&mut self, outcome: Outcome) {
        self.finished = true;
        let mut notes = Notes::default();
        note(|taken| notes = std::mem::take(taken));
        let sample = Sample {
            tool: self.tool,
            queued: self.queued,
            asked: self.asked,
            run: self.ready.map_or(Duration::ZERO, |ready| ready.elapsed()),
            outcome,
            unchanged: notes.unchanged,
            stages: notes.stages,
        };
        dsh_prelude::tracing::debug!(
            tool = sample.tool,
            queued_ms = sample.queued.as_millis() as u64,
            asked_ms = sample.asked.as_millis() as u64,
            run_ms = sample.run.as_millis() as u64,
            outcome = ?sample.outcome,
            "computer use call"
        );
        self.board.count(&self.session, &self.model, &sample);
        keep(
            &mut SAMPLES.lock().expect("timing samples poisoned"),
            sample,
        );
    }
}

impl Drop for Clock<'_> {
    fn drop(&mut self) {
        if !self.finished {
            self.record(Outcome::Stopped);
        }
    }
}

fn keep(samples: &mut VecDeque<Sample>, sample: Sample) {
    if samples.len() == KEPT {
        samples.pop_front();
    }
    samples.push_back(sample);
}

/// The kept samples, oldest first.
pub fn samples() -> Vec<Sample> {
    SAMPLES
        .lock()
        .expect("timing samples poisoned")
        .iter()
        .cloned()
        .collect()
}

/// Nearest-rank percentile of the run time of successful calls, `p` in 0..=100.
pub fn run_percentile(p: u8) -> Option<Duration> {
    let mut runs: Vec<_> = samples()
        .into_iter()
        .filter(|s| s.outcome == Outcome::Done)
        .map(|s| s.run)
        .collect();
    if runs.is_empty() {
        return None;
    }
    runs.sort();
    let rank = (usize::from(p.min(100)) * runs.len()).div_ceil(100).max(1);
    Some(runs[rank - 1])
}

/// Tool and model pairs, chats and samples the board keeps at most.
const ROWS: usize = 200;
const CHATS: usize = 64;
const RECENT: usize = 100;
const LONGEST_MODEL: usize = 80;
/// How long finished calls wait to be written together.
const WRITE_AFTER: Duration = Duration::from_secs(10);
/// A larger file is not one the board wrote.
const LARGEST_FILE: u64 = 1024 * 1024;
const VERSION: u64 = 1;

/// The counts of a [`Row`], in the order they are kept.
const COUNTS: [&str; 7] = [
    "calls",
    "refused",
    "failed",
    "stopped",
    "unchanged",
    "read_after_action",
    "run_ms",
];

/// Counts of one tool with one model, and its stages.
#[derive(Clone, Default)]
struct Row {
    counts: [u64; COUNTS.len()],
    stages: Stages,
}

#[derive(Default)]
struct Pending {
    /// Counted since the last write.
    rows: BTreeMap<(&'static str, String), Row>,
    /// Chats whose last call was an action.
    acted: HashSet<String>,
    writing: bool,
}

/// How calls end and what they cost, for each tool and model, added up in one
/// file over the runs of DSH. Several processes may add to it; two writes at
/// the same moment can lose one of them.
#[derive(Default)]
pub(crate) struct Board {
    file: Option<PathBuf>,
    pending: Arc<Mutex<Pending>>,
}

impl Board {
    /// A board without a file counts nothing.
    pub(crate) fn new(file: Option<PathBuf>) -> Self {
        Self {
            file,
            pending: Arc::default(),
        }
    }

    fn count(&self, session: &str, model: &str, sample: &Sample) {
        let Some(file) = &self.file else { return };
        let mut pending = self.pending.lock().expect("timing board poisoned");
        let acted = pending.acted.remove(session);
        if crate::catalog::acts(sample.tool) && sample.outcome != Outcome::Refused {
            if pending.acted.len() >= CHATS {
                pending.acted.clear();
            }
            pending.acted.insert(session.to_owned());
        }
        let model: String = model.chars().take(LONGEST_MODEL).collect();
        let key = (sample.tool, model);
        if pending.rows.len() >= ROWS && !pending.rows.contains_key(&key) {
            return;
        }
        let row = pending.rows.entry(key).or_default();
        let ended = |outcome| u64::from(sample.outcome == outcome);
        let more = [
            1,
            ended(Outcome::Refused),
            ended(Outcome::Failed),
            ended(Outcome::Stopped),
            u64::from(sample.unchanged),
            u64::from(acted && sample.tool == "get_window_state"),
            u64::try_from(sample.run.as_millis()).unwrap_or(u64::MAX),
        ];
        for (count, more) in row.counts.iter_mut().zip(more) {
            *count = count.saturating_add(more);
        }
        for (sum, more) in row.stages.0.iter_mut().zip(sample.stages.0) {
            *sum = (sum.0.saturating_add(more.0), sum.1.saturating_add(more.1));
        }
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return;
        };
        if !std::mem::replace(&mut pending.writing, true) {
            let (file, pending) = (file.clone(), self.pending.clone());
            runtime.spawn(async move {
                tokio::time::sleep(WRITE_AFTER).await;
                _ = tokio::task::spawn_blocking(move || flush(&file, &pending)).await;
            });
        }
    }
}

fn flush(file: &Path, pending: &Mutex<Pending>) {
    let rows = {
        let mut pending = pending.lock().expect("timing board poisoned");
        pending.writing = false;
        std::mem::take(&mut pending.rows)
    };
    if let Err(error) = write(file, rows, &samples()) {
        dsh_prelude::tracing::debug!(%error, "computer use timings were not written");
    }
}

fn milliseconds(took: Duration) -> Value {
    json!((took.as_secs_f64() * 10_000.0).round() / 10.0)
}

fn stages_json(stages: &Stages) -> Value {
    let mut out = Map::new();
    for (stage, name) in Stage::ALL {
        let (times, took) = stages.get(stage);
        if times > 0 {
            out.insert(name.into(), json!({ "n": times, "ms": milliseconds(took) }));
        }
    }
    Value::Object(out)
}

/// Add `rows` to the file's and replace its recent samples.
fn write(
    file: &Path,
    rows: BTreeMap<(&'static str, String), Row>,
    samples: &[Sample],
) -> std::io::Result<()> {
    let small = std::fs::metadata(file).is_ok_and(|data| data.len() <= LARGEST_FILE);
    let known = small
        .then(|| std::fs::read(file).ok())
        .flatten()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .filter(|known| known["version"] == VERSION);
    let mut sums: Vec<Value> = known
        .and_then(|known| known["rows"].as_array().cloned())
        .unwrap_or_default();
    for ((tool, model), row) in rows {
        let at = sums
            .iter()
            .position(|sum| sum["tool"] == tool && sum["model"] == *model);
        let at = at.unwrap_or_else(|| {
            sums.push(json!({ "tool": tool, "model": model, "stages": {} }));
            sums.len() - 1
        });
        let sum = &mut sums[at];
        for (name, more) in COUNTS.iter().zip(row.counts) {
            sum[name] = json!(sum[name].as_u64().unwrap_or(0).saturating_add(more));
        }
        for (stage, name) in Stage::ALL {
            let (times, took) = row.stages.get(stage);
            if times > 0 {
                let old = &sum["stages"][name];
                let before = Duration::try_from_secs_f64(old["ms"].as_f64().unwrap_or(0.0) / 1000.0)
                    .unwrap_or_default();
                sum["stages"][name] = json!({
                    "n": old["n"].as_u64().unwrap_or(0) + u64::from(times),
                    "ms": milliseconds(before.saturating_add(took)),
                });
            }
        }
    }
    sums.sort_by_key(|sum| std::cmp::Reverse(sum["calls"].as_u64()));
    sums.truncate(ROWS);
    let recent: Vec<Value> = samples[samples.len().saturating_sub(RECENT)..]
        .iter()
        .map(|sample| {
            json!({
                "tool": sample.tool,
                "outcome": format!("{:?}", sample.outcome).to_lowercase(),
                "unchanged": sample.unchanged,
                "queued_ms": milliseconds(sample.queued),
                "asked_ms": milliseconds(sample.asked),
                "run_ms": milliseconds(sample.run),
                "stages": stages_json(&sample.stages),
            })
        })
        .collect();
    let board = json!({ "version": VERSION, "rows": sums, "recent": recent });
    if let Some(directory) = file.parent() {
        std::fs::create_dir_all(directory)?;
    }
    let next = file.with_extension(format!("{}.tmp", std::process::id()));
    std::fs::write(&next, board.to_string())?;
    std::fs::rename(&next, file)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(tool: &'static str, run: Duration) -> Sample {
        Sample {
            tool,
            queued: run,
            asked: run,
            run,
            outcome: Outcome::Done,
            unchanged: false,
            stages: Stages::default(),
        }
    }

    fn scratch(name: &str) -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("dsh-cu-timing-{}-{name}.json", std::process::id()));
        _ = std::fs::remove_file(&path);
        path
    }

    #[dsh_prelude::tokio::test(crate = "dsh_prelude::tokio")]
    async fn questions_are_excluded_from_the_run_and_only_names_are_kept() {
        let board = Board::default();
        let mut clock = Clock::start("click", "a".into(), "m".into(), &board);
        clock.entered();
        clock
            .asking(dsh_prelude::tokio::time::sleep(Duration::from_millis(30)))
            .await;
        clock.ready();
        clock.finish(None);
        let sample = samples()
            .into_iter()
            .rev()
            .find(|s| s.tool == "click")
            .unwrap();
        assert!(sample.asked >= Duration::from_millis(30));
        assert!(sample.run < Duration::from_millis(30));
        assert!(run_percentile(95).is_some());
    }

    #[test]
    fn the_ring_keeps_the_most_recent_samples() {
        let mut ring = VecDeque::new();
        for n in 0..KEPT + 10 {
            keep(
                &mut ring,
                sample("type_text", Duration::from_millis(n as u64)),
            );
        }
        assert_eq!(ring.len(), KEPT);
        assert_eq!(ring.front().unwrap().run, Duration::from_millis(10));
    }

    #[dsh_prelude::tokio::test(crate = "dsh_prelude::tokio")]
    async fn a_call_collects_its_own_stages_and_how_it_ended() {
        let board = Board::new(Some(scratch("ended")));
        let error = |code: &str| HarnessError::harness("no", code);
        // Refused before it was ready, failed after it, and dropped by Stop.
        for (ready, error) in [
            (false, Some(error("APP_ACCESS_DENIED"))),
            (true, Some(error(crate::provider::DRIVER_FAILED))),
        ] {
            let mut clock = Clock::start("drag", "a".into(), "m".into(), &board);
            if ready {
                clock.ready();
            }
            clock.finish(error.as_ref());
        }
        scope(async {
            let mut clock = Clock::start("drag", "a".into(), "m".into(), &board);
            clock.ready();
            stage(Stage::Action, async {}).await;
            from_helper(
                &json!({ "dsh_stages": [["capture", 1500], ["capture", 500], ["other", 9]] }),
            );
            unchanged();
        })
        .await;
        let mut read = Clock::start("get_window_state", "a".into(), "m".into(), &board);
        read.ready();
        read.finish(None);
        let pending = board.pending.lock().unwrap();
        let drag = &pending.rows[&("drag", "m".to_owned())];
        assert_eq!(drag.counts[..5], [3, 1, 1, 1, 1]);
        assert_eq!(
            drag.stages.get(Stage::Capture),
            (2, Duration::from_millis(2))
        );
        assert_eq!(drag.stages.get(Stage::Action).0, 1);
        // The read came right after an action of the same chat.
        assert_eq!(
            pending.rows[&("get_window_state", "m".to_owned())].counts[5],
            1
        );
    }

    #[test]
    fn the_file_adds_up_stays_small_and_replaces_one_it_cannot_read() {
        let file = scratch("sums");
        let rows = |model: &str| {
            let mut row = Row::default();
            row.counts[0] = 2;
            row.stages.add(Stage::Read, Duration::from_millis(40));
            BTreeMap::from([(("click", model.to_owned()), row)])
        };
        std::fs::write(&file, "not json").unwrap();
        write(&file, rows("one"), &[]).unwrap();
        write(
            &file,
            rows("one"),
            &vec![sample("click", Duration::ZERO); 300],
        )
        .unwrap();
        let read = || serde_json::from_slice::<Value>(&std::fs::read(&file).unwrap()).unwrap();
        let board = read();
        assert_eq!(board["rows"].as_array().unwrap().len(), 1);
        assert_eq!(board["rows"][0]["calls"], 4);
        assert_eq!(
            board["rows"][0]["stages"]["read"],
            json!({ "n": 2, "ms": 80.0 })
        );
        assert_eq!(board["recent"].as_array().unwrap().len(), RECENT);
        for n in 0..ROWS + 20 {
            write(&file, rows(&format!("model {n}")), &[]).unwrap();
        }
        let board = read();
        assert_eq!(board["rows"].as_array().unwrap().len(), ROWS);
        // The most used rows stay.
        assert_eq!(board["rows"][0]["model"], "one");
        assert!(std::fs::metadata(&file).unwrap().len() < 100_000);
        std::fs::remove_file(&file).unwrap();
    }
}
