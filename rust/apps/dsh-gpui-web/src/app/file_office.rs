//! The live Office preview: a Word, Excel or PowerPoint file drawn by the Host's
//! engine in place of the PDF or grid preview, while its switch is on. The other
//! preview stays in sight until the first picture is here, and comes back when
//! the engine fails.

mod input;
mod plan;
mod show;

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use dsh_ui_prelude::components::hairline;
use dsh_ui_prelude::metrics::radius;
use dsh_ui_prelude::{ActiveTheme, Catalog, Locale};
use gpui::{
    AnyElement, Context, Instant, RenderImage, SharedString, Window, div, point, prelude::*, px,
};
use serde_json::{Value, json};

use self::plan::{Area, Shot, Want};
use super::file_image::{Content, INSET, ImageFile};
use super::file_pdf::{GAP, Page};
use super::file_view::Viewer;
use super::{Hero, photo};
use crate::transport;

/// Twips in a CSS pixel.
const TWIPS: f32 = 15.0;
/// Pictures kept for the open document.
const MAX_KEPT_BYTES: usize = 64 << 20;
const MAX_ANSWER_BYTES: u32 = 40 << 20;
/// A changed scale is drawn once it has lasted this long.
const SETTLE: Duration = Duration::from_millis(120);
/// The engine of a document that is out of sight this long ends.
const HIDDEN: Duration = Duration::from_secs(60);
/// How long "the switch is off" is believed.
const OFF_FOR: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Text,
    Sheet,
    Slides,
}

#[derive(Clone, Copy, PartialEq)]
enum Engine {
    Opening,
    Awake(u64),
    /// The Host has ended it. It starts again when something is wanted of it.
    Asleep,
}

/// The one document the engine is for.
struct Doc {
    /// Replaced with every start of an engine; late answers compare it.
    owner: Rc<()>,
    session: String,
    path: String,
    engine: Engine,
    kind: Kind,
    /// Names of the sheets or slides.
    parts: Vec<String>,
    part: usize,
    /// Places of the pages in the document, in twips. One for a sheet.
    pages: Vec<Area>,
    shots: HashMap<usize, Shot>,
    /// Pictures of the visible part, the most urgent first.
    wanted: Vec<Want>,
    /// Requests other than pictures, in order.
    queue: VecDeque<Value>,
    busy: bool,
    zoomed: (f32, Instant),
    waiting: bool,
    hidden: Option<Instant>,
    input: input::Input,
    show: Option<show::Show>,
}

#[derive(Clone, Copy)]
enum Refused {
    /// The switch is off.
    Off(Instant),
    Failed,
}

#[derive(Default)]
struct Live {
    doc: Option<Doc>,
    /// Files that show their other preview, by chat and path.
    refused: HashMap<(String, String), Refused>,
}

thread_local! {
    static LIVE: RefCell<Live> = RefCell::default();
}

/// The open document, if it is still the one `owner` was started for.
fn with_doc<T>(owner: &Rc<()>, work: impl FnOnce(&mut Doc) -> T) -> Option<T> {
    LIVE.with_borrow_mut(|live| {
        let doc = live
            .doc
            .as_mut()
            .filter(|doc| Rc::ptr_eq(&doc.owner, owner))?;
        Some(work(doc))
    })
}

fn kind_of(path: &str) -> Option<Kind> {
    let (_, extension) = path.rsplit_once('.')?;
    match extension.to_ascii_lowercase().as_str() {
        "docx" => Some(Kind::Text),
        "xlsx" => Some(Kind::Sheet),
        "pptx" => Some(Kind::Slides),
        _ => None,
    }
}

/// One answer of the Host: what it says, and the pixels of a picture.
async fn request(query: String) -> Option<(Value, Vec<u8>)> {
    let url = format!("/api/office-live?{query}");
    let (status, _, bytes) = transport::http_bytes("POST", &url, MAX_ANSWER_BYTES)
        .await
        .ok()?;
    if status != 200 {
        return None;
    }
    parse_answer(bytes)
}

fn parse_answer(mut bytes: Vec<u8>) -> Option<(Value, Vec<u8>)> {
    let length = u32::from_le_bytes(bytes.get(..4)?.try_into().ok()?) as usize;
    let head = serde_json::from_slice(bytes.get(4..4_usize.checked_add(length)?)?).ok()?;
    bytes.drain(..4 + length);
    Some((head, bytes))
}

fn flagged(head: &Value, name: &str) -> bool {
    head.get(name).and_then(Value::as_bool) == Some(true)
}

fn close_engine(id: u64, cx: &mut Context<Hero>) {
    cx.spawn(async move |_, _| {
        request(format!("op=close&id={id}")).await;
    })
    .detach();
}

/// The picture of an answer's pixels.
fn picture(width: u32, height: u32, mut pixels: Vec<u8>) -> Option<Arc<RenderImage>> {
    // The renderer reads blue first.
    for pixel in pixels.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
    let pixels = image::RgbaImage::from_raw(width, height, pixels)?;
    Some(Arc::new(RenderImage::new([image::Frame::new(pixels)])))
}

/// Release the open document and end its engine.
fn close_doc(cx: &mut Context<Hero>) {
    let Some(mut doc) = LIVE.with_borrow_mut(|live| live.doc.take()) else {
        return;
    };
    for (_, shot) in doc.shots.drain() {
        photo::release(&mut Some(shot.picture), cx);
    }
    if let Some(show) = doc.show.take() {
        show::leave(show, cx);
    }
    if let Engine::Awake(id) = doc.engine {
        close_engine(id, cx);
    }
}

/// Show the other preview of the open document from now on.
fn refuse(refused: Refused, cx: &mut Context<Hero>) {
    let key = LIVE.with_borrow(|live| {
        live.doc
            .as_ref()
            .map(|doc| (doc.session.clone(), doc.path.clone()))
    });
    close_doc(cx);
    if let Some(key) = key {
        LIVE.with_borrow_mut(|live| live.refused.insert(key, refused));
    }
    cx.notify();
}

fn notice_text(locale: Locale) -> &'static str {
    match locale {
        Locale::En => "The live preview is not working. This is the simple preview.",
        Locale::Zh => "实时预览无法使用。当前显示的是简易预览。",
        Locale::Ja => "ライブプレビューが動作していません。簡易プレビューを表示しています。",
        Locale::Es => "La vista previa en vivo no funciona. Esta es la vista previa sencilla.",
        Locale::Fr => "L’aperçu en direct ne fonctionne pas. Voici l’aperçu simple.",
        Locale::De => "Die Live-Vorschau funktioniert nicht. Dies ist die einfache Vorschau.",
        Locale::Ru => "Живой предпросмотр не работает. Это простой предпросмотр.",
        Locale::Pt => "A visualização ao vivo não está funcionando. Esta é a visualização simples.",
    }
}

/// The places of a Word file's pages, as "x, y, width, height; …".
fn rectangles(text: &str) -> Vec<Area> {
    text.split(';')
        .filter_map(|page| {
            let mut numbers = page
                .split(',')
                .map(|number| number.trim().parse::<f32>().ok());
            Some(Area {
                x: numbers.next()??,
                y: numbers.next()??,
                width: numbers.next()??,
                height: numbers.next()??,
            })
        })
        .collect()
}

impl Doc {
    /// Take over the description of the document the engine opened.
    fn describe(&mut self, head: &Value) -> bool {
        let number = |name: &str| {
            head.get(name)
                .and_then(Value::as_f64)
                .map(|value| value as f32)
        };
        let (Some(width), Some(height)) = (number("width"), number("height")) else {
            return false;
        };
        self.kind = match head.get("documentType").and_then(Value::as_u64) {
            Some(0) => Kind::Text,
            Some(1) => Kind::Sheet,
            Some(2) => Kind::Slides,
            _ => return false,
        };
        let names = head
            .get("parts")
            .and_then(Value::as_array)
            .into_iter()
            .flatten();
        self.parts = names
            .map(|part| {
                part.get("name")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned()
            })
            .collect();
        self.part = self.part.min(self.parts.len().saturating_sub(1));
        let whole = Area {
            x: 0.0,
            y: 0.0,
            width,
            height,
        };
        self.pages = match self.kind {
            Kind::Text => rectangles(
                head.get("rectangles")
                    .and_then(Value::as_str)
                    .unwrap_or_default(),
            ),
            Kind::Sheet => vec![whole],
            Kind::Slides => vec![whole; self.parts.len()],
        };
        !self.pages.is_empty()
    }

    /// The first wanted picture that is not there.
    fn missing(&self) -> Option<Want> {
        self.wanted
            .iter()
            .find(|want| !want.done_by(self.shots.get(&want.page)))
            .copied()
    }

    fn paint_request(&self, want: &Want) -> Value {
        // The pages of a Word file share one canvas; a sheet or slide has its own.
        let origin = match self.kind {
            Kind::Text => self.pages[want.page],
            Kind::Sheet | Kind::Slides => Area::default(),
        };
        let mut asked = json!({
            "op": "paint",
            "x": (origin.x + want.area.x).round() as u64,
            "y": (origin.y + want.area.y).round() as u64,
            "width": want.area.width.round().max(1.0) as u64,
            "height": want.area.height.round().max(1.0) as u64,
            "pixelWidth": want.pixels.0,
            "pixelHeight": want.pixels.1,
        });
        match self.kind {
            Kind::Text => {}
            Kind::Sheet => asked["part"] = self.part.into(),
            Kind::Slides => asked["part"] = want.page.into(),
        }
        asked
    }
}

/// What a request was, to read its answer.
struct Sent {
    /// The sheet or slide that was open.
    part: usize,
    painted: bool,
    asked: Value,
    /// The picture of a slideshow.
    frame: Option<show::Frame>,
}

/// A page as it is laid out, in CSS pixels of the scrolled content.
struct Placed {
    page: usize,
    left: f32,
    top: f32,
    width: f32,
    height: f32,
}

impl Hero {
    /// The body of an Office file while the live preview serves it. `None` shows
    /// the preview that is there without it.
    pub(super) fn office_body(
        &self,
        path: &str,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        // The browser version keeps the preview it has.
        if cfg!(target_arch = "wasm32") {
            return None;
        }
        let kind = kind_of(path)?;
        if !matches!(self.file_viewer(path), Viewer::Pdf | Viewer::Sheet) {
            return None;
        }
        let session = self.file_scope()?;
        let key = (session.clone(), path.to_owned());
        match LIVE.with_borrow(|live| live.refused.get(&key).copied()) {
            Some(Refused::Failed) => return Some(self.office_notice(path, window, cx)),
            Some(Refused::Off(at)) if Instant::now().duration_since(at) < OFF_FOR => return None,
            _ => {}
        }
        let held = LIVE.with_borrow(|live| {
            live.doc.as_ref().map(|doc| {
                (
                    doc.session.clone(),
                    doc.path.clone(),
                    doc.owner.clone(),
                    doc.pages.is_empty(),
                )
            })
        });
        let owner = match held {
            Some((held_session, held_path, owner, opening))
                if held_session == session && held_path == path =>
            {
                if opening {
                    return None;
                }
                owner
            }
            // There is one engine: a second file beside its document keeps the other preview.
            Some((held_session, held_path, ..))
                if held_session == session && self.panels.shows_file(&held_path) =>
            {
                return None;
            }
            _ => {
                let (hero, path) = (cx.weak_entity(), path.to_owned());
                cx.defer(move |cx| {
                    let _ = hero.update(cx, |hero, cx| hero.office_open(session, path, cx));
                });
                return None;
            }
        };
        if with_doc(&owner, |doc| doc.show.is_some()) == Some(true) {
            return Some(self.office_stage(&owner, window, cx));
        }
        let file = self.shown_image(path)?;
        let p = cx.theme().palette;
        let pane = file.scroll.bounds().size;
        if pane.width <= px(0.0) {
            // The pane is measured by its first layout.
            window.on_next_frame(|window, _| window.refresh());
        }
        let device = window.scale_factor();
        let snap = |length: f32| (length * device).round().max(1.0) / device;
        let (pane_width, pane_height) = (f32::from(pane.width), f32::from(pane.height));
        let room = (pane_width - 2.0 * INSET).max(1.0);
        let offset = file.scroll.offset();
        let view = Area {
            x: f32::from(-offset.x),
            y: f32::from(-offset.y),
            width: pane_width,
            height: pane_height,
        };

        // Lay the pages out as the PDF preview does, so that changing over moves nothing.
        let (pages, shown_page) = with_doc(&owner, |doc| {
            let pages: Vec<Area> = doc.pages.clone();
            (pages, doc.part)
        })?;
        let css = |page: &Area| (page.width / TWIPS, page.height / TWIPS);
        let zoom = file.zoom(css(&pages[0]).0, pane_width);
        let mut placed = Vec::with_capacity(pages.len());
        let (first_top, sheet_left) = match kind {
            Kind::Sheet => (input::HEADER_HEIGHT, input::HEADER_WIDTH),
            _ => (INSET, INSET),
        };
        let (mut top, mut widest) = (first_top, 0.0_f32);
        for (index, page) in pages.iter().enumerate() {
            let (width, height) = css(page);
            let scale = match file.scale {
                Some(scale) => scale,
                None => (room / width).min(1.0),
            };
            let (width, height) = (snap(width * scale), snap(height * scale));
            widest = widest.max(width);
            placed.push(Placed {
                page: index,
                left: 0.0,
                top: snap(top),
                width,
                height,
            });
            top += height + GAP;
        }
        let across = widest.max(room) + sheet_left + INSET;
        for place in &mut placed {
            place.left = if kind == Kind::Sheet {
                sheet_left
            } else {
                snap((across - place.width) / 2.0)
            };
        }
        // What of each page is in the pane, from the page's own corner.
        let visible: Vec<(&Placed, Area)> = placed
            .iter()
            .filter_map(|place| {
                let page = Area {
                    x: place.left,
                    y: place.top,
                    width: place.width,
                    height: place.height,
                };
                let seen = view.within(&page);
                (!seen.is_empty()).then(|| (place, seen.shifted(-place.left, -place.top)))
            })
            .collect();
        let budget = plan::budget(MAX_KEPT_BYTES, visible.len());
        let wanted: Vec<Want> = visible
            .iter()
            .map(|(place, seen)| {
                let scale = place.width / css(&pages[place.page]).0;
                Want::new(
                    place.page,
                    (place.width, place.height),
                    *seen,
                    device,
                    budget,
                    TWIPS / scale,
                )
            })
            .collect();
        let covered = with_doc(&owner, |doc| {
            if doc.zoomed.0 != zoom {
                doc.zoomed = (zoom, Instant::now());
            }
            let covered = wanted.iter().any(|want| doc.shots.contains_key(&want.page));
            doc.wanted = wanted;
            let places = placed
                .iter()
                .map(|place| input::Place::new(place, &doc.pages[place.page]));
            doc.input.places = places.collect();
            if let (Kind::Sheet, Some(place)) = (kind, placed.first()) {
                let twips = doc.pages[0].width / place.width;
                doc.input.see(view.shifted(-place.left, -place.top), twips);
            }
            covered
        })?;
        if pane.width > px(0.0) {
            let (hero, owner) = (cx.weak_entity(), owner.clone());
            cx.defer(move |cx| {
                let _ = hero.update(cx, |hero, cx| hero.office_pump(owner, cx));
            });
        }
        let behind = match &file.content {
            Content::Pages(pages) if kind != Kind::Sheet => Some(pages),
            _ => None,
        };
        // The PDF stays in sight until a picture of the engine can take its place.
        if behind.is_some_and(|pages| !pages.is_empty()) && !covered {
            return None;
        }

        let sheets: Vec<AnyElement> = placed
            .iter()
            .filter(|place| {
                place.top + place.height >= view.y - view.height
                    && place.top <= view.y + 2.0 * view.height
            })
            .map(|place| {
                let scale = place.width / css(&pages[place.page]).0 / TWIPS;
                let shot = with_doc(&owner, |doc| {
                    doc.shots
                        .get(&place.page)
                        .map(|shot| (shot.picture.clone(), shot.area))
                })
                .flatten();
                let under = behind
                    .and_then(|pages| pages.get(place.page))
                    .and_then(|page| page.picture.as_ref());
                let marks = with_doc(&owner, |doc| doc.marks(place.page)).unwrap_or_default();
                div()
                    .absolute()
                    .overflow_hidden()
                    .left(px(place.left))
                    .top(px(place.top))
                    .w(px(place.width))
                    .h(px(place.height))
                    .bg(if shot.is_none() && under.is_none() {
                        p.alias_bg_skeleton
                    } else {
                        gpui::white().into()
                    })
                    .shadow(cx.theme().elevation_prominent(p.alias_border_l4))
                    .children(
                        under
                            .filter(|_| shot.is_none())
                            .map(|picture| photo::photo(picture, 0.0)),
                    )
                    .children(shot.map(|(picture, area)| {
                        div()
                            .absolute()
                            .left(px(area.x * scale))
                            .top(px(area.y * scale))
                            .w(px(area.width * scale))
                            .h(px(area.height * scale))
                            .child(photo::photo(&picture, 0.0))
                    }))
                    .children(marks.into_iter().map(|mark| mark.element(scale, cx)))
                    .into_any_element()
            })
            .collect();
        let mut content = div()
            .relative()
            .flex_none()
            .w(px(across))
            .h(px((top - GAP + INSET).max(pane_height)))
            .children(sheets);
        if let (Kind::Sheet, Some(place)) = (kind, placed.first()) {
            let scale = place.width / css(&pages[0]).0;
            content = content.children(self.office_headers(&owner, scale, (view.x, view.y), cx));
        }
        let content = self.office_input(&owner, path, content, cx);
        let frame = self
            .zoom_frame(path, zoom, div().child(content), cx)
            .bg(p.alias_bg_document_preview);
        if kind != Kind::Sheet {
            return Some(frame.into_any_element());
        }
        let parts = with_doc(&owner, |doc| doc.parts.clone())?;
        Some(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .child(frame)
                .child(self.office_tabs(&owner, parts, shown_page, cx))
                .into_any_element(),
        )
    }

    /// The names of the sheets below the grid.
    fn office_tabs(
        &self,
        owner: &Rc<()>,
        parts: Vec<String>,
        shown: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let tabs = parts.into_iter().enumerate().map(|(index, name)| {
            let owner = owner.clone();
            div()
                .id(("office-sheet", index))
                .flex_none()
                .px(px(10.0))
                .py(px(3.0))
                .rounded(px(radius::SM))
                .cursor_pointer()
                .text_color(if index == shown {
                    p.alias_label_primary
                } else {
                    p.alias_label_secondary
                })
                .when(index == shown, |tab| tab.bg(p.alias_interactive_bg_hover))
                .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                .on_click(cx.listener(move |hero, _, _, cx| hero.office_part(&owner, index, cx)))
                .child(SharedString::from(name))
        });
        div()
            .id("office-sheets")
            .flex()
            .flex_none()
            .gap(px(2.0))
            .px(px(8.0))
            .py(px(4.0))
            .overflow_x_scroll()
            .border_t(hairline())
            .border_color(p.alias_border_l2)
            .text_size(px(12.0))
            .line_height(px(18.0))
            .children(tabs)
            .into_any_element()
    }

    fn office_part(&mut self, owner: &Rc<()>, part: usize, cx: &mut Context<Self>) {
        let changed = with_doc(owner, |doc| {
            if doc.part == part {
                return None;
            }
            doc.part = part;
            doc.queue.push_back(json!({ "op": "part", "part": part }));
            doc.wanted.clear();
            doc.input.forget();
            Some((doc.path.clone(), std::mem::take(&mut doc.shots)))
        })
        .flatten();
        let Some((path, shots)) = changed else {
            return;
        };
        for (_, shot) in shots {
            photo::release(&mut Some(shot.picture), cx);
        }
        if let Some(file) = self.image_file(&path) {
            file.scroll.set_offset(point(px(0.0), px(0.0)));
        }
        self.office_pump(owner.clone(), cx);
        cx.notify();
    }

    /// The other preview under a sentence that says why it is shown.
    fn office_notice(&self, path: &str, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.theme().palette;
        let text = notice_text(cx.global::<Catalog>().locale());
        let fallback = match self.file_viewer(path) {
            Viewer::Sheet => self.sheet_file_body(path, cx),
            _ => self.pdf_file_body(path, window, cx),
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(
                div()
                    .flex_none()
                    .px(px(12.0))
                    .py(px(6.0))
                    .border_b(hairline())
                    .border_color(p.alias_border_l2)
                    .text_size(px(12.0))
                    .line_height(px(18.0))
                    .text_color(p.alias_label_secondary)
                    .child(text),
            )
            .child(fallback)
            .into_any_element()
    }

    /// Start the engine for `path`, in place of any other.
    fn office_open(&mut self, session: String, path: String, cx: &mut Context<Self>) {
        let Some(kind) = kind_of(&path) else {
            return;
        };
        if self.file_scope().as_ref() != Some(&session) || !self.panels.shows_file(&path) {
            return;
        }
        let owner = Rc::new(());
        // A document whose engine the Host ended keeps its pictures.
        let again = LIVE.with_borrow_mut(|live| {
            let doc = live
                .doc
                .as_mut()
                .filter(|doc| doc.session == session && doc.path == path)?;
            if doc.engine != Engine::Asleep {
                return Some(false);
            }
            (doc.engine, doc.owner, doc.busy, doc.waiting) =
                (Engine::Opening, owner.clone(), false, false);
            Some(true)
        });
        match again {
            Some(false) => return,
            Some(true) => {}
            None => {
                close_doc(cx);
                LIVE.with_borrow_mut(|live| {
                    live.doc = Some(Doc {
                        owner: owner.clone(),
                        session: session.clone(),
                        path: path.clone(),
                        engine: Engine::Opening,
                        kind,
                        parts: Vec::new(),
                        part: 0,
                        pages: Vec::new(),
                        shots: HashMap::new(),
                        wanted: Vec::new(),
                        queue: VecDeque::new(),
                        busy: false,
                        zoomed: (0.0, Instant::now()),
                        waiting: false,
                        hidden: None,
                        input: input::Input::default(),
                        show: None,
                    });
                });
            }
        }
        if self.shown_image(&path).is_none() {
            self.panels.images.push(ImageFile::new(path.clone()));
        }
        let query = format!(
            "op=open&sessionId={}&path={}",
            crate::platform::encode_uri_component(&session),
            crate::platform::encode_uri_component(&path),
        );
        let opened = owner.clone();
        cx.spawn(async move |hero, cx| {
            let answer = request(query).await;
            let _ = hero.update(cx, |hero, cx| hero.office_opened(opened, answer, cx));
        })
        .detach();
        self.office_watch(owner, cx);
    }

    fn office_opened(
        &mut self,
        owner: Rc<()>,
        answer: Option<(Value, Vec<u8>)>,
        cx: &mut Context<Self>,
    ) {
        let head = answer.map(|(head, _)| head).unwrap_or(Value::Null);
        let id = head.get("id").and_then(Value::as_u64);
        if with_doc(&owner, |_| ()).is_none() {
            if let Some(id) = id {
                close_engine(id, cx);
            }
            return;
        }
        if flagged(&head, "off") {
            return refuse(Refused::Off(Instant::now()), cx);
        }
        if flagged(&head, "gone") {
            // Another window took the engine.
            with_doc(&owner, |doc| doc.engine = Engine::Asleep);
            return;
        }
        let Some(id) = id else {
            return refuse(Refused::Failed, cx);
        };
        let described = with_doc(&owner, |doc| {
            doc.engine = Engine::Awake(id);
            if !doc.describe(&head) {
                return None;
            }
            if doc.kind == Kind::Sheet && doc.part > 0 {
                doc.queue
                    .push_front(json!({ "op": "part", "part": doc.part }));
            }
            Some((doc.path.clone(), doc.kind, doc.pages[0]))
        })
        .flatten();
        let Some((path, kind, page)) = described else {
            return refuse(Refused::Failed, cx);
        };
        if let Some(file) = self.image_file(&path)
            && kind == Kind::Sheet
        {
            // The zoom controls work on the sizes of the file's entry.
            file.content =
                Content::Pages(vec![Page::sized((page.width / TWIPS, page.height / TWIPS))]);
            file.scale.get_or_insert(1.0);
            let missing = head
                .get("missingFonts")
                .and_then(Value::as_array)
                .into_iter()
                .flatten();
            file.missing_fonts = missing
                .filter_map(Value::as_str)
                .map(|font| SharedString::from(font.to_owned()))
                .collect();
        }
        cx.notify();
    }

    /// End the engine of a document that is closed, out of sight or switched off.
    fn office_watch(&mut self, owner: Rc<()>, cx: &mut Context<Self>) {
        cx.spawn(async move |hero, cx| {
            for tick in 1_u32.. {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let Ok(Some(id)) = hero.update(cx, |hero, cx| hero.office_tick(&owner, cx)) else {
                    return;
                };
                let _ = hero.update(cx, |hero, cx| hero.office_show_in_use(&owner, cx));
                if tick % 5 != 0 {
                    continue;
                }
                let Some(id) = id else {
                    continue;
                };
                let Some((head, _)) = request(format!("op=status&id={id}")).await else {
                    continue;
                };
                let _ = hero.update(cx, |hero, cx| {
                    if with_doc(&owner, |_| ()).is_none() {
                        return;
                    }
                    if flagged(&head, "off") {
                        refuse(Refused::Off(Instant::now()), cx);
                    } else if flagged(&head, "gone") {
                        with_doc(&owner, |doc| doc.engine = Engine::Asleep);
                        hero.office_end_show(&owner, cx);
                    }
                });
            }
        })
        .detach();
    }

    /// `None` when there is nothing left to watch, else the engine's number if
    /// one is running.
    fn office_tick(&mut self, owner: &Rc<()>, cx: &mut Context<Self>) -> Option<Option<u64>> {
        let (session, path) = with_doc(owner, |doc| (doc.session.clone(), doc.path.clone()))?;
        let open = self.file_scope().as_ref() == Some(&session) && self.panels.has_file_tab(&path);
        let shown = open && self.panels.shows_file(&path);
        let (id, gone) = with_doc(owner, |doc| {
            let since = (!shown).then(|| *doc.hidden.get_or_insert_with(Instant::now));
            if shown {
                doc.hidden = None;
            }
            let id = match doc.engine {
                Engine::Awake(id) => Some(id),
                _ => None,
            };
            (
                id,
                !open || since.is_some_and(|since| Instant::now().duration_since(since) >= HIDDEN),
            )
        })?;
        if gone {
            close_doc(cx);
            return None;
        }
        Some(id)
    }

    /// A file that is read again starts over, also after a failure.
    pub(super) fn office_reload(&mut self, path: &str, cx: &mut Context<Self>) {
        let held = LIVE.with_borrow_mut(|live| {
            live.refused.retain(|(_, refused), _| refused != path);
            live.doc.as_ref().is_some_and(|doc| doc.path == path)
        });
        if held {
            close_doc(cx);
        }
    }

    /// Send the next request, one at a time.
    fn office_pump(&mut self, owner: Rc<()>, cx: &mut Context<Self>) {
        enum Next {
            Send(u64, Value, Option<Want>),
            Wake(String, String),
            Settle,
        }
        let next = with_doc(&owner, |doc| {
            if doc.busy || doc.pages.is_empty() {
                return None;
            }
            if let Some(show) = doc.show.as_mut() {
                let Engine::Awake(id) = doc.engine else {
                    return None;
                };
                let asked = doc.queue.pop_front().or_else(|| show.request())?;
                doc.busy = true;
                return Some(Next::Send(id, asked, None));
            }
            let want = doc.missing();
            if doc.queue.is_empty() && want.is_none() && doc.input.headers_wanted().is_none() {
                return None;
            }
            let id = match doc.engine {
                Engine::Awake(id) => id,
                Engine::Asleep => return Some(Next::Wake(doc.session.clone(), doc.path.clone())),
                Engine::Opening => return None,
            };
            if let Some(asked) = doc.queue.pop_front() {
                doc.busy = true;
                return Some(Next::Send(id, asked, None));
            }
            let Some(want) = want else {
                let asked = doc.input.headers_wanted()?;
                doc.busy = true;
                return Some(Next::Send(id, input::headers_request(&asked), None));
            };
            // While the scale changes the old picture is stretched.
            if doc.shots.contains_key(&want.page)
                && Instant::now().duration_since(doc.zoomed.1) < SETTLE
            {
                return (!std::mem::replace(&mut doc.waiting, true)).then_some(Next::Settle);
            }
            doc.busy = true;
            Some(Next::Send(id, doc.paint_request(&want), Some(want)))
        })
        .flatten();
        match next {
            None => {}
            Some(Next::Wake(session, path)) => self.office_open(session, path, cx),
            Some(Next::Settle) => {
                cx.spawn(async move |hero, cx| {
                    cx.background_executor().timer(SETTLE).await;
                    let _ = hero.update(cx, |hero, cx| {
                        with_doc(&owner, |doc| doc.waiting = false);
                        hero.office_pump(owner, cx);
                    });
                })
                .detach();
            }
            Some(Next::Send(id, asked, want)) => {
                let part = with_doc(&owner, |doc| doc.part).unwrap_or_default();
                let query = format!(
                    "op=call&id={id}&q={}",
                    crate::platform::encode_uri_component(&asked.to_string()),
                );
                cx.spawn(async move |hero, cx| {
                    let answer = request(query).await;
                    let (head, pixels) = answer.unwrap_or((Value::Null, Vec::new()));
                    let (mut drawn, mut frame) = (None, None);
                    match want {
                        Some(want) => {
                            let convert =
                                async move { picture(want.pixels.0, want.pixels.1, pixels) };
                            let made = cx.background_executor().spawn(convert).await;
                            drawn = made.map(|picture| (want, picture));
                        }
                        None if !pixels.is_empty() => {
                            let head = head.clone();
                            let convert = async move { show::frame(&head, pixels) };
                            frame = cx.background_executor().spawn(convert).await;
                        }
                        None => {}
                    }
                    let sent = Sent {
                        part,
                        painted: want.is_some(),
                        asked,
                        frame,
                    };
                    let _ = hero.update(cx, |hero, cx| {
                        hero.office_answered(owner, head, sent, drawn, cx)
                    });
                })
                .detach();
            }
        }
    }

    fn office_answered(
        &mut self,
        owner: Rc<()>,
        head: Value,
        sent: Sent,
        drawn: Option<(Want, Arc<RenderImage>)>,
        cx: &mut Context<Self>,
    ) {
        if with_doc(&owner, |doc| doc.busy = false).is_none() {
            return;
        }
        if flagged(&head, "off") {
            return refuse(Refused::Off(Instant::now()), cx);
        }
        if flagged(&head, "gone") {
            with_doc(&owner, |doc| doc.engine = Engine::Asleep);
            self.office_end_show(&owner, cx);
            return self.office_pump(owner, cx);
        }
        if sent.asked["op"] == "presentation" && !flagged(&head, "failed") {
            self.office_show_answered(&owner, &head, &sent.asked, sent.frame, cx);
            cx.notify();
            return self.office_pump(owner, cx);
        }
        if !flagged(&head, "ok") || sent.painted && drawn.is_none() {
            return refuse(Refused::Failed, cx);
        }
        let old = with_doc(&owner, |doc| {
            let mut old = Vec::new();
            // A picture of the sheet or size that was left meanwhile is dropped.
            if let Some((want, picture)) = drawn {
                // Every slide is a page of its own.
                let current = doc.kind != Kind::Sheet || sent.part == doc.part;
                if current && doc.wanted.iter().any(|now| now.page == want.page) {
                    old.extend(doc.shots.insert(want.page, Shot::new(want, picture)));
                    let visible: Vec<usize> = doc.wanted.iter().map(|want| want.page).collect();
                    for page in plan::evicted(&doc.shots, &visible, MAX_KEPT_BYTES) {
                        old.extend(doc.shots.remove(&page));
                    }
                } else {
                    old.push(Shot::new(want, picture));
                }
            }
            // A sheet's size is known when it is shown.
            if let (Kind::Sheet, Some(width), Some(height)) = (
                doc.kind,
                head.get("width").and_then(Value::as_f64),
                head.get("height").and_then(Value::as_f64),
            ) {
                doc.pages = vec![Area {
                    x: 0.0,
                    y: 0.0,
                    width: width as f32,
                    height: height as f32,
                }];
            }
            old
        })
        .unwrap_or_default();
        self.office_hear(&owner, &head, &sent, cx);
        for shot in old {
            photo::release(&mut Some(shot.picture), cx);
        }
        cx.notify();
        self.office_pump(owner, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_is_a_head_followed_by_pixels() {
        let head = br#"{"ok":true}"#;
        let mut bytes = (head.len() as u32).to_le_bytes().to_vec();
        bytes.extend(head);
        bytes.extend([1, 2, 3, 4]);
        let (head, pixels) = parse_answer(bytes).unwrap();
        assert!(flagged(&head, "ok"));
        assert_eq!(pixels, [1, 2, 3, 4]);
        assert!(parse_answer(vec![200, 0, 0, 0, b'{']).is_none());
    }

    #[test]
    fn word_pages_come_from_their_rectangles() {
        let pages = rectangles("284, 284, 12240, 15840; 284, 16408, 12240, 15840;");
        assert_eq!(pages.len(), 2);
        assert_eq!(
            pages[1],
            Area {
                x: 284.0,
                y: 16408.0,
                width: 12240.0,
                height: 15840.0
            }
        );
    }
}
