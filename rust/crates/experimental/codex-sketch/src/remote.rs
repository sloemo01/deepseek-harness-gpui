//! A board whose window runs somewhere else: DSH's browser page draws on a
//! board of the Host. The page asks for an `Act`, a `Feed` tells it what the
//! board became, and a `Mirror` is the board as the page has it. Strokes and
//! pictures both sides already have are named by their place, not sent again.
use super::{
    document::{Document, Drawn, Image, Layer, LayerAction, MAX_LAYERS, MAX_STROKES, Stroke},
    state::{Error, Kind, RunState, View},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;

/// What a window asks of a board.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "act", rename_all = "camelCase")]
pub enum Act {
    /// Keeps an agent out until `Release`.
    Hold,
    Release,
    /// Puts a packed document on the board if it is still at `revision`.
    Commit { revision: u64, doc: Value },
    Layer { action: LayerAction, id: u64, value: Value },
    Undo,
    Redo,
    Save { name: Option<String>, untitled: String },
    SaveIfChanged { untitled: String },
    Fresh { untitled: String },
    Load { id: String, untitled: String },
    Delete { id: String },
    Import {
        name: String,
        #[serde(with = "text")]
        bytes: Vec<u8>,
        untitled: String,
    },
    Checkpoint { revision: u64 },
    DismissRecovered,
    Stop,
    Resume,
    Drafts,
    /// The board's versions for a replay, the one shown last.
    Timeline,
    /// The outlines of characters.
    Letters { text: String },
}
/// Bytes as base64.
mod text {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use serde::{Deserialize, Deserializer, Serializer, de::Error};

    pub fn serialize<S: Serializer>(bytes: &[u8], out: S) -> Result<S::Ok, S::Error> {
        out.serialize_str(&STANDARD.encode(bytes))
    }
    pub fn deserialize<'a, D: Deserializer<'a>>(from: D) -> Result<Vec<u8>, D::Error> {
        STANDARD.decode(String::deserialize(from)?).map_err(D::Error::custom)
    }
}

fn strokes(doc: &Document) -> impl Iterator<Item = &Arc<Stroke>> {
    doc.layers.iter().flat_map(|layer| &layer.strokes)
}
fn pictures(doc: &Document) -> impl Iterator<Item = &Arc<Image>> {
    doc.layers.iter().filter_map(|layer| layer.image.as_ref())
}
fn places(doc: &Document) -> HashMap<*const Stroke, usize> {
    strokes(doc).enumerate().map(|(place, stroke)| (Arc::as_ptr(stroke), place)).collect()
}

/// `doc` for a side that has `base`. Strokes of `base` are `[place, count]`.
fn pack(doc: &Document, base: &Document) -> Value {
    let known = places(base);
    let layer = |layer: &Layer| {
        let mut out: Vec<Value> = Vec::new();
        let mut run: Option<(usize, usize)> = None;
        for stroke in &layer.strokes {
            match (known.get(&Arc::as_ptr(stroke)), &mut run) {
                (Some(place), Some((from, count))) if *from + *count == *place => *count += 1,
                (place, run) => {
                    out.extend(run.take().map(|run| json!(run)));
                    match place {
                        Some(place) => *run = Some((*place, 1)),
                        None => out.push(json!(stroke)),
                    }
                }
            }
        }
        out.extend(run.map(|run| json!(run)));
        let image = layer.image.as_ref().map(|image| {
            let had = pictures(base).position(|other| Arc::ptr_eq(other, image) || other.src == image.src);
            json!({"src":had.map_or_else(|| json!(image.src), |place| json!(place)),
                "x":image.x, "y":image.y, "width":image.width, "height":image.height})
        });
        json!({"id":layer.id, "name":layer.name, "visible":layer.visible, "blend":layer.blend, "strokes":out, "image":image})
    };
    let own = places(doc);
    let order: Option<Vec<_>> = doc.order.as_ref().and_then(|order| {
        order.iter().map(|(layer, stroke)| Some((*layer, *own.get(&Arc::as_ptr(stroke))?))).collect()
    });
    json!({"width":doc.width, "height":doc.height, "ratio":doc.ratio, "active":doc.active, "nextId":doc.next_id,
        "layers":doc.layers.iter().map(layer).collect::<Vec<_>>(), "order":order})
}

/// The document `pack` made for a side that has `base`.
pub(crate) fn unpack(packed: &Value, base: &Document) -> Option<Document> {
    let (known, had): (Vec<_>, Vec<_>) = (strokes(base).collect(), pictures(base).collect());
    let layer = |packed: &Value| {
        let mut own = Vec::new();
        for item in packed["strokes"].as_array()? {
            if item.is_array() {
                let (from, count) = <(usize, usize)>::deserialize(item).ok()?;
                own.extend(known.get(from..from.checked_add(count)?)?.iter().map(|stroke| Arc::clone(stroke)));
            } else {
                own.push(Arc::new(Stroke::deserialize(item).ok()?));
            }
        }
        let side = |name: &str| packed["image"][name].as_f64();
        let image = match &packed["image"]["src"] {
            Value::Null => None,
            src => {
                let place = (side("x")?, side("y")?, side("width")?, side("height")?);
                let old = src.as_u64().map(|at| had.get(at as usize).copied()).map_or(Some(None), |old| old.map(Some))?;
                Some(match old {
                    Some(old) if (old.x, old.y, old.width, old.height) == place => Arc::clone(old),
                    old => {
                        let mut image = match old {
                            Some(old) => Image::clone(old),
                            None => Image::new(src.as_str()?.into(), 0., 0., 0., 0.),
                        };
                        (image.x, image.y, image.width, image.height) = place;
                        Arc::new(image)
                    }
                })
            }
        };
        Some(Layer {
            id: packed["id"].as_u64()?,
            name: packed["name"].as_str()?.into(),
            visible: packed["visible"].as_bool()?,
            blend: Deserialize::deserialize(&packed["blend"]).ok()?,
            strokes: own,
            image,
        })
    };
    let side = |name: &str| packed[name].as_u64().filter(|side| (1..=2048).contains(side)).map(|side| side as u32);
    let mut doc = Document {
        width: side("width")?,
        height: side("height")?,
        ratio: packed["ratio"].as_str()?.into(),
        active: packed["active"].as_u64()?,
        next_id: packed["nextId"].as_u64()?,
        layers: packed["layers"].as_array()?.iter().map(layer).collect::<Option<_>>()?,
        order: None,
    };
    if !(1..=MAX_LAYERS).contains(&doc.layers.len()) || doc.stroke_count() > MAX_STROKES || doc.layer(doc.active).is_none() {
        return None;
    }
    if let Some(order) = Option::<Vec<(u64, usize)>>::deserialize(&packed["order"]).ok()? {
        let own: Vec<_> = strokes(&doc).cloned().collect();
        let drawn: Option<Drawn> = order.into_iter().map(|(layer, place)| Some((layer, own.get(place)?.clone()))).collect();
        doc.order = Some(Arc::new(drawn?));
    }
    Some(doc)
}

/// Versions of one board, each packed for a side that has the one before.
pub(crate) fn pack_all(docs: &[Document]) -> Value {
    let mut before = Document::default();
    let pack = |doc: &Document| {
        let packed = pack(doc, &before);
        before = doc.clone();
        packed
    };
    docs.iter().map(pack).collect()
}
pub fn unpack_all(packed: &Value) -> Option<Vec<Document>> {
    let mut before = Document::default();
    let unpack = |packed: &Value| {
        before = unpack(packed, &before)?;
        Some(before.clone())
    };
    packed.as_array()?.iter().map(unpack).collect()
}

/// Tells one window what its board became.
#[derive(Default)]
pub struct Feed {
    /// The revision and the document the window has.
    sent: Option<(u64, Document)>,
}
impl Feed {
    pub fn tell(&mut self, view: &View) -> Value {
        let mut told = json!(view);
        if self.sent.as_ref().is_none_or(|(revision, _)| *revision != view.revision) {
            let base = self.sent.take().map_or_else(Document::default, |(_, doc)| doc);
            told["doc"] = pack(&view.doc, &base);
            self.sent = Some((view.revision, view.doc.clone()));
        }
        told
    }
}

/// The Host's board as a window elsewhere has it. What the user draws is there
/// at once, before the Host has it.
#[derive(Default)]
pub struct Mirror {
    view: View,
    /// What the Host told last; the next it tells names strokes of it.
    told: Option<View>,
    /// Acts the Host has not answered.
    waiting: usize,
}
impl Mirror {
    pub fn view(&self) -> &View {
        &self.view
    }
    /// Whether the Host has told anything yet.
    pub fn known(&self) -> bool {
        self.told.is_some()
    }
    /// The next `hear` is the first of a new feed. Nothing is drawn until then.
    pub fn restart(&mut self) {
        self.told = None;
    }
    /// False when `told` does not follow what was heard before.
    pub fn hear(&mut self, told: &Value) -> bool {
        let Ok(mut next) = View::deserialize(told) else { return false };
        let first = self.told.is_none();
        let base = self.told.take().map_or_else(Document::default, |told| told.doc);
        next.doc = match told.get("doc") {
            Some(doc) => match unpack(doc, &base) {
                Some(doc) => doc,
                None => return false,
            },
            None => base,
        };
        if !first && next.revision == self.view.revision {
            // The window keeps the strokes it drew itself, and what it painted of them.
            next.doc = self.view.doc.clone();
        }
        (self.view.run, self.view.runs) = (next.run, next.runs);
        if first {
            self.view = next.clone();
        }
        self.told = Some(next);
        self.settle();
        true
    }
    /// Shows a change of the user at once. The answer goes to the Host.
    pub fn commit(&mut self, revision: u64, doc: Document) -> Result<Act, Error> {
        if !self.known() || self.view.run == RunState::Drawing || revision != self.view.revision {
            return Err(Error { kind: Kind::Stale, message: super::state::STALE.into() });
        }
        let act = Act::Commit { revision, doc: pack(&doc, &self.view.doc) };
        self.view.doc = doc;
        self.view.revision += 1;
        (self.view.dirty, self.view.undo, self.view.redo, self.view.replay) = (true, true, false, true);
        Ok(act)
    }
    pub fn asked(&mut self) {
        self.waiting += 1;
    }
    pub fn answered(&mut self) {
        self.waiting = self.waiting.saturating_sub(1);
        self.settle();
    }
    /// The Host refused a change, which is shown already. Its board has to be
    /// told from the start.
    pub fn refused(&mut self, error: &Error) {
        self.waiting = 0;
        self.view.problem = Some(error.message.clone());
        self.restart();
    }
    fn settle(&mut self) {
        if let Some(told) = self.told.as_ref().filter(|told| self.waiting == 0 && told.revision >= self.view.revision) {
            self.view = told.clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Boards, apply, commands::Report, store::tests::Folder};

    /// A page and the Host's board, with the wire between them as text.
    struct Page {
        _folder: Folder,
        board: Arc<crate::Board>,
        feed: Feed,
        mirror: Mirror,
    }
    impl Page {
        fn new() -> Self {
            let folder = Folder::new();
            let boards = Boards::new(folder.0.clone());
            let board = boards.get("s");
            let mut page = Self { _folder: folder, board, feed: Feed::default(), mirror: Mirror::default() };
            page.hear();
            page
        }
        fn hear(&mut self) -> usize {
            let text = self.feed.tell(&self.board.watch().borrow()).to_string();
            assert!(self.mirror.hear(&serde_json::from_str(&text).unwrap()));
            text.len()
        }
        fn send(&mut self, act: &Act) -> Result<Value, Error> {
            self.board.perform(serde_json::from_str(&json!(act).to_string()).unwrap())
        }
        fn ask(&mut self, act: Act) -> Result<Value, Error> {
            self.mirror.asked();
            let done = self.send(&act);
            self.mirror.answered();
            self.hear();
            done
        }
        /// What the user draws: a rectangle with this name.
        fn drawn(&self, id: &str) -> Document {
            let command = json!([{"op":"stroke","id":id,"shape":"rectangle","color":"#123456","fill":true,
                "points":[{"x":0.1,"y":0.1},{"x":0.3,"y":0.30000000000000004}]}]);
            apply(&self.mirror.view().doc, &command, &mut Report::default()).unwrap()
        }
        fn draw(&mut self, id: &str) -> Act {
            let doc = self.drawn(id);
            let act = self.mirror.commit(self.mirror.view().revision, doc).unwrap();
            self.mirror.asked();
            act
        }
        fn ids(doc: &Document) -> Vec<&str> {
            strokes(doc).map(|stroke| stroke.id.as_str()).collect()
        }
        fn same(&self) {
            let (here, there) = (self.mirror.view(), self.board.watch().borrow().clone());
            assert_eq!(json!(here), json!(there));
            assert_eq!(json!(here.doc), json!(there.doc));
        }
    }

    #[test]
    fn a_page_shows_its_strokes_at_once_and_the_host_gets_only_new_ones() {
        let mut page = Page::new();
        let (first, second) = (page.draw("a"), page.draw("b"));
        assert_eq!(Page::ids(&page.mirror.view().doc), ["a", "b"]);
        let own = page.mirror.view().doc.layers[0].strokes.clone();
        assert!(!json!(second).to_string().contains("\"a\""), "a stroke the Host has is not sent again");

        // The Host's word on the first stroke does not take back the second.
        page.send(&first).unwrap();
        page.hear();
        page.mirror.answered();
        assert_eq!(Page::ids(&page.mirror.view().doc), ["a", "b"]);
        page.send(&second).unwrap();
        page.mirror.answered();
        page.hear();
        page.same();

        // The page keeps the strokes it drew, through what others do later too.
        page.ask(Act::Layer { action: LayerAction::Add, id: 1, value: Value::Null }).unwrap();
        page.ask(Act::Undo).unwrap();
        page.ask(Act::Undo).unwrap();
        page.same();
        let kept = &page.mirror.view().doc.layers[0].strokes;
        assert!(kept.len() == 1 && Arc::ptr_eq(&kept[0], &own[0]));
        assert!(page.hear() < 300, "nothing new is told in a few words");
    }

    #[test]
    fn a_refused_change_is_taken_back_with_its_reason() {
        let mut page = Page::new();
        let act = page.draw("mine");
        page.board.execute(&json!({"action":"inspect"}), "Untitled").unwrap();
        let error = page.send(&act).unwrap_err();
        page.mirror.refused(&error);
        assert_eq!(page.mirror.view().problem.as_ref(), Some(&error.message));
        page.feed = Feed::default();
        page.hear();
        page.same();
        assert_eq!((page.mirror.view().doc.stroke_count(), page.mirror.view().run), (0, RunState::Drawing));
        assert!(page.mirror.commit(0, page.drawn("late")).is_err(), "nothing is drawn while an agent does");
        page.board.stop();
        page.hear();
        let act = page.draw("next");
        page.send(&act).unwrap();
        page.mirror.answered();
        page.hear();
        page.same();
        assert_eq!(Page::ids(&page.mirror.view().doc), ["next"]);
    }

    #[test]
    fn pictures_drafts_and_versions_reach_the_page() {
        let mut page = Page::new();
        let png = tiny_skia::Pixmap::new(40, 20).unwrap().encode_png().unwrap();
        page.ask(Act::Import { name: "photo.png".into(), bytes: png, untitled: "Untitled".into() }).unwrap();
        page.same();
        // Another canvas moves the picture, which is not sent again.
        let mut doc = page.mirror.view().doc.clone();
        doc.resize("16:9").unwrap();
        let act = page.mirror.commit(1, doc).unwrap();
        assert!(!json!(act).to_string().contains("base64"));
        page.ask(act).unwrap();
        page.same();
        page.ask(Act::Save { name: Some("Bridge".into()), untitled: String::new() }).unwrap();
        let drafts: Vec<crate::Draft> = serde_json::from_value(page.ask(Act::Drafts).unwrap()).unwrap();
        assert_eq!(drafts[0].name, "Bridge");
        let versions = unpack_all(&page.ask(Act::Timeline).unwrap()).unwrap();
        assert_eq!(json!(versions.last().unwrap()), json!(page.mirror.view().doc));
        assert_eq!(versions.iter().map(|doc| doc.width).collect::<Vec<_>>(), [1024, 1024, 1024]);
        assert!(crate::plan(&versions[..2], &versions[2], 1000.).length() > 0.);
        // A page that opens later hears everything.
        (page.feed, page.mirror) = Default::default();
        page.hear();
        page.same();
    }

    #[test]
    fn a_packed_document_that_names_a_missing_stroke_is_refused() {
        let page = Page::new();
        let doc = page.drawn("a");
        let packed = pack(&doc, &doc);
        assert!(unpack(&packed, &Document::default()).is_none() && unpack(&packed, &doc).is_some());
    }
}
