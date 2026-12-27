//! The board of one session: its document and history, its drafts, and the runs
//! in which an agent draws on it (sketch-agent-run.js, sketch-session-state.js,
//! sketch-document-lifecycle.js, `createSketchCommandSession`). The host and the
//! window share it. While an agent draws, the window only looks.
use super::{
    commands::{Report, apply},
    document::{Document, Layer, LayerAction, MAX_LAYERS, Point},
    effects::finite,
    formats, measure,
    paint::Painter,
    preview::{self, Mode, Options, Part},
    remote::{Act, pack_all, unpack},
    replay,
    state::{Error, Kind, RunState, STALE, Saved, View},
    store::{Row, Store},
    text,
};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant, SystemTime};
use tokio::sync::watch;

/// How long a run stays open without a call.
pub const IDLE: Duration = Duration::from_secs(900);
const MAX_UNDO: usize = 30;
const MAX_REQUEST: usize = 2_000_000;
const MAX_IDLE_BOARDS: usize = 8;
const EDITED: &str = "Sketch is being edited; retry after it settles";

/// What a call answers: its result, and the picture to show with it.
#[derive(Clone, Debug)]
pub struct Reply {
    pub value: Value,
    pub png: Option<Vec<u8>>,
}

#[derive(Default)]
struct Run {
    state: RunState,
    /// Changes when a run is stopped from outside, so a late answer is dropped.
    generation: u64,
    number: u64,
    id: String,
    pending: bool,
    editing: bool,
    finished: Option<(Value, Reply)>,
    touched: Option<Instant>,
}

struct Done {
    id: String,
    request: Value,
    reply: Reply,
    receipt: Value,
    size: usize,
}

struct Content {
    id: String,
    revision: u64,
    doc: Document,
    undo: Vec<Document>,
    redo: Vec<Document>,
    timeline: Vec<Document>,
    saved: Option<Saved>,
    dirty: bool,
    recovered: bool,
    problem: Option<String>,
    done: VecDeque<Done>,
    /// Keeps the drawing's layers at the size they are measured at.
    measured: Painter,
}
impl Content {
    fn new() -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            revision: 0,
            doc: Document::default(),
            undo: Vec::new(),
            redo: Vec::new(),
            timeline: Vec::new(),
            saved: None,
            dirty: false,
            recovered: false,
            problem: None,
            done: VecDeque::new(),
            measured: Painter::default(),
        }
    }
    fn commit(&mut self, next: Document) {
        replay::record(&mut self.timeline, &self.doc);
        self.undo.push(std::mem::replace(&mut self.doc, next));
        if self.undo.len() > MAX_UNDO {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.revision += 1;
        self.dirty = true;
    }
    /// Takes back, or repeats, up to `steps` changes.
    fn history(&mut self, back: bool, steps: usize) -> usize {
        let (from, to) = if back { (&mut self.undo, &mut self.redo) } else { (&mut self.redo, &mut self.undo) };
        let mut taken = 0;
        while taken < steps
            && let Some(doc) = from.pop()
        {
            to.push(std::mem::replace(&mut self.doc, doc));
            taken += 1;
        }
        if taken > 0 {
            self.revision += 1;
            self.dirty = true;
        }
        taken
    }
    fn replace(&mut self, doc: Document, saved: Option<Saved>) {
        let revision = self.revision + 1;
        *self = Self { revision, doc, saved, ..Self::new() };
    }
    fn import(&mut self, name: &str, bytes: &[u8], visible: bool) -> Result<(), Error> {
        if self.doc.layers.len() >= MAX_LAYERS {
            return Err("Layer limit".into());
        }
        let image = formats::import_picture(bytes, &self.doc)?;
        let mut next = self.doc.clone();
        let id = next.next_id;
        next.next_id += 1;
        next.layers.push(Layer {
            id,
            name: name.chars().take(40).collect(),
            visible,
            blend: None,
            strokes: Vec::new(),
            image: Some(Arc::new(image)),
        });
        if visible {
            next.active = id;
        }
        self.commit(next);
        Ok(())
    }
    fn snapshot(&self) -> Value {
        let layers: Vec<_> = self
            .doc
            .layers
            .iter()
            .map(|layer| {
                let mut row = json!({
                    "id":layer.id, "name":layer.name, "visible":layer.visible, "strokes":layer.strokes.len(),
                    "image":layer.image.is_some(),
                });
                if let Some(blend) = layer.blend {
                    row["blend"] = json!(blend);
                }
                row
            })
            .collect();
        json!({
            "documentId":self.id, "revision":self.revision, "width":self.doc.width, "height":self.doc.height,
            "active":self.doc.active, "layers":layers, "strokeCount":self.doc.stroke_count(),
        })
    }
    fn progress(&mut self) -> Option<(f64, Vec<Value>)> {
        if !self.doc.has_picture() {
            return None;
        }
        let (reference, drawing) =
            preview::measured_pair(&self.doc, Part::WHOLE, 480., &mut self.measured).ok()?;
        Some(measure::difference(&reference, &drawing, 6, 8, 3))
    }
}

/// A request's number, or `fallback` when it has none.
fn integer(request: &Value, name: &str, fallback: usize, range: (usize, usize)) -> Result<usize, Error> {
    let (from, to) = range;
    match &request[name] {
        Value::Null => Ok(fallback),
        value => value
            .as_u64()
            .map(|value| value as usize)
            .filter(|value| (from..=to).contains(value))
            .ok_or_else(|| format!("{name} must be an integer from {from} to {to}").into()),
    }
}
fn part(request: &Value) -> Result<Option<Part>, Error> {
    let value = &request["box"];
    if value.is_null() {
        return Ok(None);
    }
    let side = |name: &str| value[name].as_f64();
    let part = || Some(Part { x: side("x")?, y: side("y")?, width: side("width")?, height: side("height")? });
    part()
        .filter(|p| p.x >= 0. && p.y >= 0. && p.width >= 0.02 && p.height >= 0.02)
        .filter(|p| p.x + p.width <= 1.0001 && p.y + p.height <= 1.0001)
        .map(Some)
        .ok_or_else(|| "box must be {x,y,width,height} inside 0..1, at least 0.02 wide and high".into())
}
fn point(value: &Value, x: &str, y: &str) -> Option<Point> {
    Some(Point { x: finite(&value[x], 0., 1.)?, y: finite(&value[y], 0., 1.)? })
}
/// Writes whole numbers without a fraction, as the commands are written.
fn tidy(value: &mut Value) {
    match value {
        Value::Array(list) => list.iter_mut().for_each(tidy),
        Value::Object(map) => map.values_mut().for_each(tidy),
        Value::Number(number) if number.is_f64() => {
            let whole = number.as_f64().filter(|n| n.fract() == 0. && n.abs() < 9e15);
            if let Some(whole) = whole {
                *value = json!(whole as i64);
            }
        }
        _ => (),
    }
}
fn now() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |time| time.as_millis() as u64)
}

pub struct Board {
    session: String,
    store: Arc<Store>,
    content: Mutex<Content>,
    run: Mutex<Run>,
    view: watch::Sender<View>,
    /// Shared with the other boards of the process.
    activity: watch::Sender<u64>,
}

impl Board {
    /// A board with what was kept of it, or else the draft `saved`.
    fn open(session: &str, store: Arc<Store>, saved: Option<&str>, activity: watch::Sender<u64>) -> Self {
        let mut content = Content::new();
        let kept = store.recover(session).and_then(|row| match (row, saved) {
            (Some(row), _) => Ok(Some((row, true))),
            (None, Some(id)) => Ok(store.get(id)?.map(|row| (row, false))),
            _ => Ok(None),
        });
        match kept {
            Ok(Some((row, recovered))) => {
                let saved = (!recovered).then_some(Saved { id: row.id, name: row.name });
                content.replace(row.doc, saved);
                (content.dirty, content.recovered) = (recovered, recovered);
            }
            Ok(None) => (),
            Err(error) => content.problem = Some(error.message),
        }
        let view = watch::Sender::new(View::default());
        let board =
            Self { session: session.into(), store, content: Mutex::new(content), run: Mutex::default(), view, activity };
        board.publish(&board.content());
        board
    }
    fn content(&self) -> MutexGuard<'_, Content> {
        self.content.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn run(&self) -> MutexGuard<'_, Run> {
        self.run.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn publish(&self, content: &Content) {
        self.view.send_modify(|view| {
            *view = View {
                doc: content.doc.clone(),
                revision: content.revision,
                run: view.run,
                runs: view.runs,
                saved: content.saved.clone(),
                dirty: content.dirty,
                recovered: content.recovered,
                undo: !content.undo.is_empty(),
                redo: !content.redo.is_empty(),
                replay: !content.timeline.is_empty(),
                problem: content.problem.clone(),
            };
        });
    }
    fn change_state(&self, run: &mut Run, state: RunState) {
        run.state = state;
        self.view.send_modify(|view| (view.run, view.runs) = (state, run.number));
        self.activity.send_modify(|count| *count += 1);
    }

    /// Follows what the window shows. Never waits for a call that is running.
    pub fn watch(&self) -> watch::Receiver<View> {
        self.view.subscribe()
    }
    pub fn session(&self) -> &str {
        &self.session
    }
    pub fn store(&self) -> &Arc<Store> {
        &self.store
    }

    // Runs.

    /// Ends the run at once. What it has drawn stays.
    pub fn stop(&self) {
        let mut run = self.run();
        run.generation += 1;
        self.change_state(&mut run, RunState::Stopped);
    }
    /// Lets an agent draw again.
    pub fn resume(&self) {
        let mut run = self.run();
        run.generation += 1;
        self.change_state(&mut run, RunState::Idle);
    }
    /// Ends a run that has had no call for `idle`.
    pub fn expire(&self, idle: Duration) {
        let mut run = self.run();
        if run.state == RunState::Drawing && !run.pending && run.touched.is_none_or(|at| at.elapsed() >= idle) {
            run.generation += 1;
            self.change_state(&mut run, RunState::Failed);
        }
    }

    /// Answers one call of the drawing tool. `untitled` names a draft that has
    /// no name yet.
    pub fn execute(&self, request: &Value, untitled: &str) -> Result<Reply, Error> {
        if !request.is_object() {
            return Err("Invalid sketch request".into());
        }
        let action = request["action"].as_str().unwrap_or_default();
        let version = {
            let mut run = self.run();
            if run.state == RunState::Stopped {
                return Err("Drawing stopped by the user. Do not retry until they enable drawing again.".into());
            }
            if run.pending || run.editing {
                return Err(EDITED.into());
            }
            if action != "inspect" && request["runId"] != *run.id {
                return Err("Drawing run changed; inspect again".into());
            }
            if run.state == RunState::Finished
                && let Some((_, reply)) = run.finished.as_ref().filter(|(finished, _)| finished == request)
            {
                return Ok(reply.clone());
            }
            if run.state != RunState::Drawing {
                if action != "inspect" {
                    return Err("Start drawing with inspect".into());
                }
                run.number += 1;
                run.id = format!("run-{}", run.number);
                run.finished = None;
                self.change_state(&mut run, RunState::Drawing);
            }
            run.pending = true;
            run.generation
        };
        let result = self.command(request, untitled);
        let mut run = self.run();
        (run.pending, run.touched) = (false, Some(Instant::now()));
        let current = version == run.generation;
        match result {
            Ok(mut reply) if current => {
                reply.value["runId"] = json!(run.id);
                tidy(&mut reply.value);
                if action == "finish" {
                    run.finished = Some((request.clone(), reply.clone()));
                    self.change_state(&mut run, RunState::Finished);
                }
                Ok(reply)
            }
            Ok(_) => Err("Drawing interrupted".into()),
            Err(error) if !current || matches!(error.kind, Kind::Batch | Kind::Stale) => Err(error),
            Err(error) => {
                self.change_state(&mut run, RunState::Failed);
                let message = format!(
                    "{} Call inspect to obtain the current runId and revision before retrying.",
                    error.message
                );
                Err(Error { message, ..error })
            }
        }
    }

    fn command(&self, request: &Value, untitled: &str) -> Result<Reply, Error> {
        let size = request.to_string().len();
        if size > MAX_REQUEST {
            return Err("Sketch batch is too large".into());
        }
        let mut content = self.content();
        let content = &mut *content;
        let action = request["action"].as_str().unwrap_or_default();
        let plain = |value| Ok(Reply { value, png: None });
        if action == "inspect" {
            return plain(inspect(content, request)?);
        }
        if request["documentId"] != *content.id {
            return Err("Document changed; inspect again".into());
        }
        let stale = |message: &str| Error { kind: Kind::Stale, message: message.into() };
        let revision = &request["revision"];
        match action {
            "preview" => return look(content, request),
            "measure" => return plain(numbers(content, request)?),
            "undo" => {
                let steps = integer(request, "steps", 1, (1, 20))?;
                if !revision.is_null() && *revision != content.revision {
                    return Err(stale(STALE));
                }
                let undone = content.history(true, steps);
                self.publish(content);
                let mut value = content.snapshot();
                value["undone"] = json!(undone);
                return plain(value);
            }
            "apply" | "save" | "finish" | "reference" => (),
            _ => return Err("Unknown sketch action".into()),
        }
        let id = request["requestId"].as_str().filter(|id| !id.is_empty() && id.chars().count() <= 100);
        let id = format!("{}:{}", content.id, id.ok_or("A unique requestId is required")?);
        let mut key = request.clone();
        key.as_object_mut().expect("checked by the caller").remove("runId");
        if let Some(done) = content.done.iter().find(|done| done.id == id) {
            if done.request != key {
                return Err("requestId reused with different content".into());
            }
            return Ok(done.reply.clone());
        }
        if revision.is_null() {
            return Err(stale("revision is required: copy it from the last result"));
        }
        if *revision != content.revision {
            return Err(stale(STALE));
        }
        let mut more = Map::new();
        let mut png = None;
        let worst = |(error, worst): (f64, Vec<Value>)| json!({"error":error,"worst":worst});
        match action {
            "apply" => {
                let before = content.progress();
                let mut report = Report::default();
                let next = apply(&content.doc, &request["commands"], &mut report).map_err(|cause| Error {
                    kind: Kind::Batch,
                    message: format!("{cause} Correct the batch and retry with the same runId and revision; nothing was applied."),
                })?;
                let old: HashMap<_, _> = strokes(&content.doc).map(|(layer, stroke)| ((layer, &stroke.id), stroke)).collect();
                let changed: Vec<_> = strokes(&next)
                    .filter(|(layer, stroke)| !old.get(&(*layer, &stroke.id)).is_some_and(|old| Arc::ptr_eq(old, stroke)))
                    .map(|(layer, stroke)| json!({"layer":layer,"id":stroke.id}))
                    .collect();
                drop(old);
                content.commit(next);
                more.insert("changedObjects".into(), json!(changed[..changed.len().min(100)]));
                more.insert("changedObjectCount".into(), json!(changed.len()));
                if !report.warnings.is_empty() {
                    more.insert("warnings".into(), json!(report.warnings));
                }
                if report.clamped > 0 {
                    more.insert("clampedPoints".into(), json!(report.clamped));
                }
                if let Some((previous, after)) = before.and_then(|before| Some((before.0, content.progress()?))) {
                    let mut progress = worst(after);
                    progress["previous"] = json!(previous);
                    more.insert("progress".into(), progress);
                }
            }
            "reference" => {
                let refuse = "A PNG, JPEG or WebP reference image is required";
                let image = request["image"].as_str().filter(|image| image.len() <= 1_900_000).ok_or(refuse)?;
                let data = ["png", "jpeg", "webp"]
                    .iter()
                    .find_map(|kind| image.strip_prefix(&format!("data:image/{kind};base64,")))
                    .ok_or(refuse)?;
                use base64::Engine;
                let bytes = base64::engine::general_purpose::STANDARD.decode(data).map_err(|_| refuse)?;
                content.import(request["name"].as_str().unwrap_or("reference"), &bytes, false)?;
            }
            _ => {
                let name = match &request["name"] {
                    Value::Null => None,
                    name => Some(name.as_str().filter(|name| name.chars().count() <= 60).ok_or("Invalid draft name")?),
                };
                if action == "finish" {
                    let options = Options { mode: Mode::Drawing, ..Options::default() };
                    png = Some(formats::png(&preview::compose(&content.doc, options)?)?);
                }
                self.save_content(content, name, untitled)?;
                if png.is_some() {
                    let delivery = json!({"status":"saved","documentId":content.id,"revision":content.revision});
                    more.insert("delivery".into(), delivery);
                }
                if let Some(progress) = content.progress() {
                    more.insert("progress".into(), worst(progress));
                }
            }
        }
        self.publish(content);
        let mut value = content.snapshot();
        value.as_object_mut().expect("a snapshot is an object").extend(more);
        let receipt = json!({"requestId":request["requestId"],"action":action,"revision":content.revision});
        let reply = Reply { value, png };
        let size = size + reply.png.as_ref().map_or(0, Vec::len);
        content.done.push_back(Done { id, request: key, reply: reply.clone(), receipt, size });
        while content.done.len() > 128
            || content.done.len() > 1 && content.done.iter().map(|done| done.size).sum::<usize>() > 4_000_000
        {
            content.done.pop_front();
        }
        if action == "apply" && request["look"] == true {
            let mode = if content.doc.has_picture() { Mode::Side } else { Mode::Canvas };
            let picture = preview::compose(&content.doc, Options { mode, ..Options::default() })?;
            return Ok(Reply { png: Some(formats::png(&picture)?), ..reply });
        }
        Ok(reply)
    }

    fn save_content(&self, content: &mut Content, name: Option<&str>, untitled: &str) -> Result<(), Error> {
        let name = name.map(str::trim).filter(|name| !name.is_empty());
        let (id, old) = match &content.saved {
            Some(saved) => (saved.id.clone(), Some(saved.name.as_str())),
            None => (uuid::Uuid::new_v4().to_string(), None),
        };
        let row = Row { id, name: name.or(old).unwrap_or(untitled).into(), updated: now(), doc: content.doc.clone() };
        self.store.save(&row, &self.session)?;
        content.saved = Some(Saved { id: row.id, name: row.name });
        (content.dirty, content.recovered) = (false, false);
        Ok(())
    }
    fn save_changes(&self, content: &mut Content, untitled: &str) -> Result<(), Error> {
        if !content.dirty {
            return Ok(());
        }
        if content.doc.has_content() || content.saved.is_some() {
            return self.save_content(content, None, untitled);
        }
        self.store.clear_recovery(&self.session)?;
        (content.dirty, content.recovered) = (false, false);
        Ok(())
    }

    // The window's side. Each is refused while an agent draws.

    /// Keeps an agent out while the user draws, types or works with files.
    /// False when the agent was first.
    pub fn begin_edit(&self) -> bool {
        let mut run = self.run();
        let free = !run.pending && run.state != RunState::Drawing;
        run.editing |= free;
        free
    }
    pub fn end_edit(&self) {
        self.run().editing = false;
    }
    fn edit<T>(&self, change: impl FnOnce(&mut Content) -> Result<T, Error>) -> Result<T, Error> {
        {
            let run = self.run();
            if run.pending || run.state == RunState::Drawing {
                return Err(EDITED.into());
            }
        }
        let mut content = self.content();
        let result = change(&mut content);
        self.publish(&content);
        result
    }
    /// Puts the user's change of `revision` on the board, as one step back.
    pub fn commit(&self, revision: u64, doc: Document) -> Result<(), Error> {
        self.edit(|content| {
            if content.revision != revision {
                return Err(Error { kind: Kind::Stale, message: STALE.into() });
            }
            content.commit(doc);
            Ok(())
        })
    }
    pub fn change_layer(&self, action: LayerAction, id: u64, value: &Value) -> Result<(), Error> {
        self.edit(|content| {
            let mut next = content.doc.clone();
            if !next.change_layer(action, id, value)? {
                return Ok(());
            }
            if action == LayerAction::Select {
                content.doc = next;
                content.revision += 1;
            } else {
                content.commit(next);
            }
            Ok(())
        })
    }
    pub fn undo(&self) -> Result<(), Error> {
        self.edit(|content| {
            content.history(true, 1);
            Ok(())
        })
    }
    pub fn redo(&self) -> Result<(), Error> {
        self.edit(|content| {
            content.history(false, 1);
            Ok(())
        })
    }
    pub fn save(&self, name: Option<&str>, untitled: &str) -> Result<(), Error> {
        self.edit(|content| self.save_content(content, name, untitled))
    }
    /// Saves the board if it changed since it was last saved.
    pub fn save_if_changed(&self, untitled: &str) -> Result<(), Error> {
        self.edit(|content| self.save_changes(content, untitled))
    }
    /// Saves the board, then starts an empty one.
    pub fn fresh(&self, untitled: &str) -> Result<(), Error> {
        self.edit(|content| {
            self.save_changes(content, untitled)?;
            content.replace(Document::default(), None);
            Ok(())
        })
    }
    /// Saves the board, then opens a draft.
    pub fn load(&self, id: &str, untitled: &str) -> Result<(), Error> {
        self.edit(|content| {
            if content.saved.as_ref().is_some_and(|saved| saved.id == id) {
                return Ok(());
            }
            let row = self.store.get(id)?.ok_or("Draft no longer exists")?;
            self.save_changes(content, untitled)?;
            content.replace(row.doc, Some(Saved { id: row.id, name: row.name }));
            Ok(())
        })
    }
    /// Deletes a draft. The board that shows it stays, as an unsaved one.
    pub fn delete(&self, id: &str) -> Result<(), Error> {
        self.edit(|content| {
            self.store.delete(id)?;
            if content.saved.take_if(|saved| saved.id == id).is_some() {
                content.dirty = content.doc.has_content();
            }
            Ok(())
        })
    }
    /// Adds a picture as a layer, or opens a draft file.
    pub fn import(&self, name: &str, bytes: &[u8], visible: bool, untitled: &str) -> Result<(), Error> {
        self.edit(|content| {
            if !name.to_lowercase().ends_with(".dsh-sketch.json") {
                return content.import(name, bytes, visible);
            }
            if bytes.len() > formats::MAX_FILE {
                return Err("File exceeds 32 MB".into());
            }
            let doc = formats::decode(std::str::from_utf8(bytes).map_err(|_| "Invalid sketch file")?)?;
            self.save_changes(content, untitled)?;
            content.replace(doc, None);
            content.dirty = true;
            Ok(())
        })
    }
    /// Does what a window asks, here or on a page.
    pub fn perform(&self, act: Act) -> Result<Value, Error> {
        match act {
            Act::Hold if !self.begin_edit() => return Err(EDITED.into()),
            Act::Hold => (),
            Act::Release => self.end_edit(),
            Act::Commit { revision, doc } => self.edit(|content| {
                let next = (content.revision == revision).then(|| unpack(&doc, &content.doc)).flatten();
                content.commit(next.ok_or(Error { kind: Kind::Stale, message: STALE.into() })?);
                Ok(())
            })?,
            Act::Layer { action, id, value } => self.change_layer(action, id, &value)?,
            Act::Undo => self.undo()?,
            Act::Redo => self.redo()?,
            Act::Save { name, untitled } => self.save(name.as_deref(), &untitled)?,
            Act::SaveIfChanged { untitled } => self.save_if_changed(&untitled)?,
            Act::Fresh { untitled } => self.fresh(&untitled)?,
            Act::Load { id, untitled } => self.load(&id, &untitled)?,
            Act::Delete { id } => self.delete(&id)?,
            Act::Import { name, bytes, untitled } => self.import(&name, &bytes, true, &untitled)?,
            Act::Checkpoint { revision } => self.checkpoint(revision)?,
            Act::DismissRecovered => self.dismiss_recovered(),
            Act::Stop => self.stop(),
            Act::Resume => self.resume(),
            Act::Drafts => return Ok(json!(self.store.list())),
            Act::Timeline => return Ok(pack_all(&self.versions())),
            Act::Letters { text } => return Ok(text::letters(&text)),
        }
        Ok(Value::Null)
    }
    pub fn dismiss_recovered(&self) {
        let mut content = self.content();
        content.recovered = false;
        self.publish(&content);
    }
    /// The board's versions for a replay, the one shown last.
    pub fn versions(&self) -> Vec<Document> {
        let content = self.content();
        content.timeline.iter().chain([&content.doc]).cloned().collect()
    }
    /// Keeps an unsaved board on disk, if it is still at `revision`.
    pub fn checkpoint(&self, revision: u64) -> Result<(), Error> {
        let row = {
            let content = self.content();
            if !content.dirty || content.revision != revision {
                return Ok(());
            }
            Row { id: self.session.clone(), name: String::new(), updated: now(), doc: content.doc.clone() }
        };
        self.store.checkpoint(&row)
    }
}

fn strokes(doc: &Document) -> impl Iterator<Item = (u64, &Arc<super::Stroke>)> {
    doc.layers.iter().flat_map(|layer| layer.strokes.iter().map(|stroke| (layer.id, stroke)))
}

fn inspect(content: &Content, request: &Value) -> Result<Value, Error> {
    let offset = match &request["offset"] {
        Value::Null => 0,
        value => value.as_u64().ok_or("offset must be a non-negative integer")? as usize,
    };
    let mut value = content.snapshot();
    let objects = content.doc.objects();
    value["protocolVersion"] = json!(2);
    value["objectCount"] = json!(objects.len());
    let recent = content.done.iter().rev().take(8).map(|done| done.receipt.clone()).collect::<Vec<_>>();
    value["recentRequests"] = recent.into_iter().rev().collect();
    if let Some(id) = request["objectId"].as_str() {
        let layer = request["layer"].as_u64().unwrap_or(content.doc.active);
        let strokes = content.doc.layer(layer).map(|layer| &layer.strokes);
        let stroke = strokes.and_then(|strokes| strokes.iter().find(|stroke| stroke.id == id));
        value["objects"] = json!([]);
        value["object"] = json!(stroke.ok_or("Object not found")?);
        return Ok(value);
    }
    value["objects"] = objects.iter().skip(offset).take(50).cloned().collect();
    if offset + 50 < objects.len() {
        value["nextOffset"] = json!(offset + 50);
    }
    if offset == 0 {
        static HELP: OnceLock<Value> = OnceLock::new();
        let help = || serde_json::from_str(include_str!("help.json")).expect("the help is JSON");
        value["help"] = HELP.get_or_init(help).clone();
    }
    Ok(value)
}

fn look(content: &Content, request: &Value) -> Result<Reply, Error> {
    let flag = |name: &str| match &request[name] {
        Value::Null => Ok(false),
        value => value.as_bool().ok_or_else(|| Error::from(format!("{name} must be true or false"))),
    };
    let (compare, grid) = (flag("compare")?, flag("grid")?);
    let mode = match &request["mode"] {
        Value::Null if compare => Mode::Compare,
        Value::Null => Mode::Canvas,
        mode if mode == "side" => Mode::Side,
        mode if mode == "diff" => Mode::Diff,
        _ => return Err("mode must be side or diff".into()),
    };
    let picture = preview::compose(&content.doc, Options { mode, grid, part: part(request)? })?;
    let mut value = content.snapshot();
    if grid {
        value["gridStep"] = json!(100);
    }
    Ok(Reply { value, png: Some(formats::png(&picture)?) })
}

fn numbers(content: &mut Content, request: &Value) -> Result<Value, Error> {
    let none = Vec::new();
    let points = match &request["points"] {
        Value::Null => &none,
        value => value.as_array().unwrap_or(&none),
    };
    let read: Option<Vec<_>> = points.iter().map(|value| point(value, "x", "y")).collect();
    let points = read
        .filter(|points| points.len() <= 40 && (request["points"].is_null() || request["points"].is_array()))
        .ok_or("points must be at most 40 {x,y} pairs inside 0..1")?;
    let (palette, regions) = (integer(request, "palette", 0, (0, 12))?, integer(request, "regions", 0, (0, 12))?);
    let scan = &request["scan"];
    let line = point(scan, "x1", "y1").zip(point(scan, "x2", "y2"));
    if !scan.is_null() && line.is_none() {
        return Err("scan must be {x1,y1,x2,y2} inside 0..1".into());
    }
    let part = part(request)?.unwrap_or(Part::WHOLE);
    let retry = |cause: String| Error {
        kind: Kind::Batch,
        message: format!("{cause} Correct the request and retry with the same runId."),
    };
    let side = |name, fallback| integer(request, name, fallback, (1, 16)).map_err(|error| retry(error.message));
    let (columns, rows) = (side("columns", 6)?, side("rows", 8)?);
    let (reference, drawing) = preview::measured_pair(&content.doc, part, 480., &mut content.measured).map_err(retry)?;
    let worst = if request["cells"] == true { columns * rows } else { 10 };
    let (error, worst) = measure::difference(&reference, &drawing, columns, rows, worst);
    let mut out = json!({"error":error,"worst":worst});
    if !points.is_empty() {
        out["points"] = json!(measure::samples(&reference, &drawing, &points));
    }
    if palette > 0 {
        out["palette"] = json!(measure::palette(&reference, palette));
    }
    if regions > 0 {
        out["regions"] = json!(measure::regions(&reference, regions));
    }
    if let Some((a, b)) = line {
        out["scan"] = json!({"reference":measure::scan(&reference, a, b),"drawing":measure::scan(&drawing, a, b)});
    }
    let mut value = content.snapshot();
    value["measure"] = out;
    Ok(value)
}

/// The boards of every session, kept while they are in use.
pub struct Boards {
    store: Arc<Store>,
    /// The longest unused first.
    open: Mutex<Vec<Arc<Board>>>,
    /// The drafts of closed boards, by session.
    closed: Mutex<HashMap<String, String>>,
    activity: watch::Sender<u64>,
}
impl Boards {
    pub fn new(folder: PathBuf) -> Self {
        Self { store: Arc::new(Store::new(folder)), open: Mutex::default(), closed: Mutex::default(), activity: watch::Sender::new(0) }
    }
    pub fn store(&self) -> &Arc<Store> {
        &self.store
    }
    /// Changes whenever a run of any board starts or ends.
    pub fn activity(&self) -> watch::Receiver<u64> {
        self.activity.subscribe()
    }
    /// The board of a session. The first call reads what was kept of it.
    pub fn get(&self, session: &str) -> Arc<Board> {
        let mut open = self.open.lock().unwrap_or_else(|e| e.into_inner());
        let board = match open.iter().position(|board| board.session == session) {
            Some(index) => open.remove(index),
            None => {
                let saved = self.closed.lock().unwrap_or_else(|e| e.into_inner()).remove(session);
                Arc::new(Board::open(session, self.store.clone(), saved.as_deref(), self.activity.clone()))
            }
        };
        self.prune(&mut open);
        open.push(board.clone());
        board
    }
    /// The board of a session that has used one.
    pub fn find(&self, session: &str) -> Option<Arc<Board>> {
        self.open.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|board| board.session == session).cloned()
    }
    /// Closes the longest unused boards that can be opened again.
    fn prune(&self, open: &mut Vec<Arc<Board>>) {
        // One that is shown has another owner.
        let unused = |board: &Arc<Board>| {
            let view = board.view.borrow();
            let resting = !matches!(view.run, RunState::Drawing | RunState::Stopped);
            Arc::strong_count(board) == 1 && resting && !view.dirty && (view.saved.is_some() || !view.doc.has_content())
        };
        let mut extra = open.iter().filter(|board| unused(board)).count().saturating_sub(MAX_IDLE_BOARDS);
        open.retain(|board| {
            let close = extra > 0 && unused(board);
            if close {
                extra -= 1;
                if let Some(saved) = &board.view.borrow().saved {
                    let mut closed = self.closed.lock().unwrap_or_else(|e| e.into_inner());
                    closed.insert(board.session.clone(), saved.id.clone());
                }
            }
            !close
        });
    }
}

static HOST: OnceLock<Boards> = OnceLock::new();
/// The boards of this process, with their drafts in `folder`.
pub fn start(folder: PathBuf) -> &'static Boards {
    HOST.get_or_init(|| Boards::new(folder))
}
/// The boards of this process; none in a window whose host runs elsewhere.
pub fn boards() -> Option<&'static Boards> {
    HOST.get()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::tests::Folder;

    fn stroke(id: &str) -> Value {
        json!({"op":"stroke","id":id,"shape":"rectangle","color":"#123456","fill":true,"points":[{"x":0.1,"y":0.1},{"x":0.5,"y":0.5}]})
    }
    struct Agent {
        _folder: Folder,
        boards: Boards,
        board: Arc<Board>,
        count: u32,
    }
    impl Agent {
        fn new() -> Self {
            let folder = Folder::new();
            let boards = Boards::new(folder.0.clone());
            let board = boards.get("s");
            Self { _folder: folder, boards, board, count: 0 }
        }
        fn call(&self, request: Value) -> Result<Reply, Error> {
            self.board.execute(&request, "Untitled")
        }
        /// Fills in the ids and the revision a good call has.
        fn act(&mut self, action: &str, more: Value) -> Result<Reply, Error> {
            self.count += 1;
            let (id, revision) = {
                let content = self.board.content();
                (content.id.clone(), content.revision)
            };
            let run = self.board.run().id.clone();
            let mut request = json!({"action":action,"runId":run,"documentId":id,"revision":revision,"requestId":self.count.to_string()});
            request.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            self.call(request)
        }
        fn state(&self) -> RunState {
            self.board.run().state
        }
    }

    #[test]
    fn a_run_stays_open_between_calls_and_finishes_once() {
        let mut agent = Agent::new();
        let first = agent.call(json!({"action":"inspect"})).unwrap().value;
        assert_eq!((&first["runId"], &first["revision"], &first["protocolVersion"]), (&json!("run-1"), &json!(0), &json!(2)));
        assert!(first["help"]["commands"]["svg"].is_string());
        let drawn = agent.act("apply", json!({"commands":[stroke("a")]})).unwrap();
        assert_eq!((&drawn.value["changedObjects"], &drawn.value["strokeCount"]), (&json!([{"layer":1,"id":"a"}]), &json!(1)));
        assert_eq!(agent.state(), RunState::Drawing);
        agent.act("save", json!({"name":"First"})).unwrap();
        assert_eq!(agent.state(), RunState::Drawing);
        let finish = json!({"action":"finish","runId":"run-1","documentId":first["documentId"],"revision":1,"requestId":"end"});
        let done = agent.call(finish.clone()).unwrap();
        assert_eq!((&done.value["delivery"]["status"], agent.state()), (&json!("saved"), RunState::Finished));
        assert_eq!(agent.call(finish).unwrap().png, done.png);
        let drafts = agent.boards.store().list();
        assert_eq!((drafts.len(), drafts[0].name.as_str()), (1, "First"));
        assert_eq!(agent.call(json!({"action":"inspect"})).unwrap().value["runId"], "run-2");
        assert!(agent.call(json!({"action":"apply","runId":"run-1"})).unwrap_err().message.contains("run changed"));
    }

    #[test]
    fn a_stopped_run_stays_stopped_until_the_user_allows_drawing() {
        let mut agent = Agent::new();
        agent.call(json!({"action":"inspect"})).unwrap();
        assert!(!agent.board.begin_edit());
        assert!(agent.board.undo().unwrap_err().message.contains("being edited"));
        agent.board.stop();
        assert!(agent.act("apply", json!({"commands":[stroke("a")]})).unwrap_err().message.contains("stopped by the user"));
        assert!(agent.call(json!({"action":"inspect"})).unwrap_err().message.contains("stopped by the user"));
        agent.board.expire(Duration::ZERO);
        assert_eq!(agent.state(), RunState::Stopped);
        agent.board.resume();
        assert!(agent.act("apply", json!({})).unwrap_err().message.contains("with inspect"));
        assert!(agent.board.begin_edit());
        assert!(agent.call(json!({"action":"inspect"})).unwrap_err().message.contains("being edited"));
        agent.board.end_edit();
        agent.call(json!({"action":"inspect"})).unwrap();
        agent.board.expire(IDLE);
        assert_eq!(agent.state(), RunState::Drawing);
        agent.board.expire(Duration::ZERO);
        assert_eq!(agent.state(), RunState::Failed);
    }

    #[test]
    fn a_batch_applies_once_and_a_wrong_one_not_at_all() {
        let mut agent = Agent::new();
        let id = agent.call(json!({"action":"inspect"})).unwrap().value["documentId"].clone();
        let request = json!({"action":"apply","runId":"run-1","documentId":id,"revision":0,"requestId":"one","commands":[stroke("a")]});
        agent.call(request.clone()).unwrap();
        assert_eq!(agent.call(request.clone()).unwrap().value["revision"], 1);
        assert_eq!(agent.board.content().doc.stroke_count(), 1);
        let mut other = request.clone();
        other["requestId"] = json!("two");
        let error = agent.call(other).unwrap_err();
        assert_eq!((error.kind, agent.state()), (Kind::Stale, RunState::Drawing));
        let bad = agent.act("apply", json!({"commands":[stroke("b"),{"op":"stroke","color":"bad"}]})).unwrap_err();
        assert!(bad.kind == Kind::Batch && bad.message.contains("same runId and revision"), "{bad}");
        assert_eq!((agent.state(), agent.board.content().revision), (RunState::Drawing, 1));
        let mut reused = request.clone();
        reused["commands"] = json!([stroke("c")]);
        let error = agent.call(reused).unwrap_err();
        assert!(error.message.contains("reused") && error.message.contains("Call inspect"), "{error}");
        assert_eq!(agent.state(), RunState::Failed);
        // A retry in a new run is answered, not applied again.
        agent.call(json!({"action":"inspect"})).unwrap();
        let mut again = request;
        again["runId"] = json!("run-2");
        agent.call(again).unwrap();
        assert_eq!(agent.board.content().revision, 1);
    }

    #[test]
    fn inspect_is_paged_and_shows_one_object_in_full() {
        let mut agent = Agent::new();
        agent.call(json!({"action":"inspect"})).unwrap();
        let many: Vec<_> = (0..60).map(|i| stroke(&format!("s{i}"))).collect();
        agent.act("apply", json!({"commands":many})).unwrap();
        let view = agent.call(json!({"action":"inspect"})).unwrap().value;
        assert_eq!((view["objects"].as_array().unwrap().len(), &view["nextOffset"], &view["objectCount"]), (50, &json!(50), &json!(60)));
        assert_eq!(view["recentRequests"], json!([{"requestId":"1","action":"apply","revision":1}]));
        let one = agent.call(json!({"action":"inspect","objectId":"s3"})).unwrap().value;
        assert_eq!((&one["object"]["id"], &one["object"]["opacity"], one["help"].is_null()), (&json!("s3"), &json!(1), true));
    }

    #[test]
    fn a_reference_is_hidden_measured_and_not_part_of_the_finished_picture() {
        let mut agent = Agent::new();
        agent.call(json!({"action":"inspect"})).unwrap();
        assert!(agent.act("measure", json!({})).unwrap_err().message.contains("no reference picture"));
        assert_eq!(agent.state(), RunState::Drawing);
        let mut red = tiny_skia::Pixmap::new(32, 32).unwrap();
        red.fill(tiny_skia::Color::from_rgba8(255, 0, 0, 255));
        let image = formats::data_url(&red.encode_png().unwrap());
        let added = agent.act("reference", json!({"image":image,"name":"ref.png"})).unwrap().value;
        assert_eq!(added["layers"][1], json!({"id":2,"name":"ref.png","visible":false,"strokes":0,"image":true}));
        assert_eq!(added["active"], 1);
        let fill = json!({"op":"stroke","shape":"rectangle","color":"#ff0000","fill":true,"points":[{"x":0,"y":0},{"x":1,"y":0.5}]});
        let drawn = agent.act("apply", json!({"commands":[fill],"look":true})).unwrap();
        let progress = &drawn.value["progress"];
        assert_eq!((&progress["previous"], progress["worst"].as_array().unwrap().len()), (&json!(66.7), 3));
        assert!((progress["error"].as_f64().unwrap() - 33.3).abs() < 0.2 && drawn.png.is_some(), "{progress}");
        let measured = agent.act("measure", json!({"palette":2,"points":[{"x":0.5,"y":0.9}],"scan":{"x1":0.5,"y1":0,"x2":0.5,"y2":1}})).unwrap().value;
        let measure = &measured["measure"];
        assert_eq!(measure["palette"], json!([{"color":"#ff0000","share":100}]));
        assert_eq!((&measure["points"][0]["reference"], &measure["points"][0]["drawing"]), (&json!("#ff0000"), &json!("#ffffff")));
        assert_eq!(measure["scan"]["drawing"].as_array().unwrap().len(), 2);
        let undone = agent.act("undo", json!({"steps":1})).unwrap().value;
        assert_eq!((&undone["undone"], &undone["strokeCount"]), (&json!(1), &json!(0)));
        let png = agent.act("finish", json!({})).unwrap().png.unwrap();
        let finished = tiny_skia::Pixmap::decode_png(&png).unwrap();
        assert!(finished.pixels().iter().all(|pixel| pixel.green() == 255), "the reference is left out");
    }

    #[test]
    fn the_window_edits_by_revision_and_keeps_what_is_not_saved() {
        let agent = Agent::new();
        let board = &agent.board;
        let mut watch = board.watch();
        let doc = |id: &str| apply(&Document::default(), &json!([stroke(id)]), &mut Report::default()).unwrap();
        board.commit(0, doc("a")).unwrap();
        assert_eq!(board.commit(0, doc("b")).unwrap_err().kind, Kind::Stale);
        assert!(watch.has_changed().unwrap());
        let view = watch.borrow_and_update().clone();
        assert!((view.revision, view.dirty, view.undo, view.redo, view.replay) == (1, true, true, false, true));
        board.undo().unwrap();
        board.redo().unwrap();
        assert_eq!(board.watch().borrow().doc.stroke_count(), 1);
        board.checkpoint(1).unwrap();
        assert!(board.store().recover("s").unwrap().is_none(), "an older revision is not kept");
        board.checkpoint(3).unwrap();
        // Another start of the app finds it.
        let again = Boards::new(agent._folder.0.clone()).get("s");
        let view = again.watch().borrow().clone();
        assert!(view.recovered && view.dirty && view.saved.is_none() && view.doc.stroke_count() == 1);
        again.fresh("Untitled").unwrap();
        let drafts = again.store().list();
        assert_eq!((drafts.len(), drafts[0].name.as_str(), again.watch().borrow().doc.stroke_count()), (1, "Untitled", 0));
        assert!(again.store().recover("s").unwrap().is_none());
        again.load(&drafts[0].id, "Untitled").unwrap();
        assert_eq!(again.watch().borrow().doc.stroke_count(), 1);
        again.delete(&drafts[0].id).unwrap();
        assert!(again.watch().borrow().saved.is_none() && again.watch().borrow().dirty);
    }

    #[test]
    fn unused_boards_close_and_open_again_from_their_draft() {
        let folder = Folder::new();
        let boards = Boards::new(folder.0.clone());
        let draw = |session: &str| {
            let board = boards.get(session);
            let doc = apply(&Document::default(), &json!([stroke("a")]), &mut Report::default()).unwrap();
            board.commit(0, doc).unwrap();
            board
        };
        draw("dirty");
        draw("saved").save(Some("Kept"), "Untitled").unwrap();
        let shown = boards.get("shown");
        for i in 0..20 {
            boards.get(&format!("blank-{i}"));
        }
        assert!(boards.find("dirty").is_some() && boards.find("shown").is_some() && boards.find("saved").is_none());
        assert!(boards.open.lock().unwrap().len() <= 12);
        assert_eq!(boards.get("saved").watch().borrow().saved.as_ref().unwrap().name, "Kept");
        drop(shown);
    }
}
