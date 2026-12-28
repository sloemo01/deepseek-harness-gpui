//! What the board's window does (sketch-studio.jsx). The board is shared with
//! the agent; the window owns only the change that is under the pointer.
use super::super::{super::Hero, t};
use super::reach::{self, Aside, Board, aside, ask};
use crate::platform::{self, File};
use dsh_experimental_codex_sketch::{
    self as engine, Act, Brush, CHECKPOINT, Document, Draft as Saved, Gesture, Handle, Kind, LayerAction, MAX_STROKES,
    Painter, Pixmap, Point, Report, RunState, Shape, Stroke, View, bounds, new_text_bounds, smooth, stroke_hit,
};
use dsh_ui_prelude::composer::{ComposerInput, ComposerInputEvent, Draft};
use gpui::{
    App, AppContext as _, Bounds, Context, Entity, FocusHandle, Focusable as _, KeyDownEvent, KeyUpEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point as At, RenderImage, ScrollWheelEvent, Subscription, Task,
    WeakEntity, Window, point,
};
use futures::FutureExt as _;
use serde_json::{Value, json};
use std::{cell::Cell, collections::HashMap, rc::Rc, sync::Arc};

/// Points all strokes of a board may have together.
const MAX_POINTS: usize = 200_000;
/// How near the pointer must be to take a handle, in window pixels.
const GRIP: f32 = 12.;
/// How near to an object counts as on it, in canvas pixels.
const REACH: f64 = 6.;
const MAX_TEXT: usize = 500;
pub(super) const WIDTHS: std::ops::RangeInclusive<f64> = 1.0..=256.0;
/// The longest side a picture of the canvas is painted at.
const MAX_SIDE: f32 = 2048.;
pub(super) const SPEEDS: [(&str, f64); 3] =
    [("sketchReplayFast", 12_000.), ("sketchReplayNormal", 30_000.), ("sketchReplaySlow", 60_000.)];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Panel {
    Files,
    Pictures,
    Layers,
    Shapes,
    Keys,
    Ratio,
    Smooth,
    Color,
}

/// A tool of the toolbar. `name` is its icon and the key of its width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Tool {
    pub name: &'static str,
    /// None selects and moves.
    pub shape: Option<Shape>,
    pub brush: Brush,
    pub label: &'static str,
    pub hint: Option<&'static str>,
    /// The width it starts with.
    width: f64,
}
const fn tool(name: &'static str, shape: Option<Shape>, label: &'static str, width: f64) -> Tool {
    Tool { name, shape, brush: Brush::Pen, label, hint: None, width }
}
const fn brush(name: &'static str, brush: Brush, label: &'static str, hint: &'static str, width: f64) -> Tool {
    Tool { name, shape: Some(Shape::Pen), brush, label, hint: Some(hint), width }
}
pub(super) const SELECT: Tool = tool("select", None, "sketchTool_select", 12.);
pub(super) const TOOLS: [Tool; 6] = [
    SELECT,
    brush("pen", Brush::Pen, "sketchBrush_pen", "sketchBrushHint_pen", 12.),
    brush("pencil", Brush::Pencil, "sketchBrush_pencil", "sketchBrushHint_pencil", 6.),
    brush("marker", Brush::Marker, "sketchBrush_marker", "sketchBrushHint_marker", 28.),
    tool("text", Some(Shape::Text), "sketchTool_text", 32.),
    tool("eraser", Some(Shape::Eraser), "sketchTool_eraser", 24.),
];
pub(super) const SHAPES: [Tool; 4] = [
    tool("line", Some(Shape::Line), "sketchTool_line", 12.),
    tool("arrow", Some(Shape::Arrow), "sketchTool_arrow", 12.),
    tool("rectangle", Some(Shape::Rectangle), "sketchTool_rectangle", 12.),
    tool("circle", Some(Shape::Circle), "sketchTool_circle", 12.),
];

/// Keys and what they do; the user can choose others.
pub(super) const KEYS: [(&str, &str, &str); 9] = [
    ("pen", "b", "sketchKey_pen"),
    ("eraser", "e", "sketchKey_eraser"),
    ("line", "l", "sketchKey_line"),
    ("rectangle", "r", "sketchKey_rectangle"),
    ("circle", "o", "sketchKey_circle"),
    ("pan", "space", "sketchKey_pan"),
    ("zoomIn", "=", "sketchKey_zoomIn"),
    ("zoomOut", "-", "sketchKey_zoomOut"),
    ("fit", "0", "sketchKey_fit"),
];

/// Text being typed on the board.
pub(super) struct TextEdit {
    pub input: Entity<ComposerInput>,
    place: Place,
    _events: Subscription,
}
enum Place {
    New(Point),
    Object(Selection),
}
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Selection {
    layer: u64,
    id: String,
}

pub(super) struct Replay {
    plan: engine::Plan,
    pub time: f64,
    pub playing: bool,
    pub speed: usize,
}
impl Replay {
    pub fn length(&self) -> f64 {
        self.plan.length()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Slide {
    /// The size or the opacity.
    Size,
    Replay,
}

/// Choices that outlive one window, as the original keeps them in the page.
#[derive(Clone)]
pub(super) struct Manner {
    pub keys: [String; KEYS.len()],
    pub shortcuts: bool,
}
impl Default for Manner {
    fn default() -> Self {
        Self { keys: KEYS.map(|(_, key, _)| key.to_owned()), shortcuts: true }
    }
}
impl Manner {
    /// The action of a key. The user's own come before the fixed ones.
    fn action(&self, key: &str) -> Option<&'static str> {
        self.keys.iter().zip(KEYS).find(|(own, _)| *own == key).map(|(_, (action, ..))| action).or(match key {
            "v" => Some("select"),
            "t" => Some("text"),
            "+" => Some("zoomIn"),
            _ => None,
        })
    }
    /// Gives an action another key; false when the key is taken.
    pub fn assign(&mut self, index: usize, key: &str) -> bool {
        let taken = self.keys.iter().enumerate().any(|(other, own)| other != index && own == key);
        let free = !taken && !matches!(key, "[" | "]") && (key == "space" || key.chars().count() == 1);
        if free {
            self.keys[index] = key.to_owned();
        }
        free
    }
}

pub(crate) struct Studio {
    pub(super) hero: WeakEntity<Hero>,
    pub(super) board: Arc<Board>,
    pub(super) view: View,
    /// What is shown: the board's document, or the one being changed.
    pub(super) doc: Document,
    pub(super) focus: FocusHandle,
    pub(super) tool: Tool,
    widths: HashMap<&'static str, f64>,
    pub(super) width: f64,
    pub(super) opacity: f64,
    pub(super) color: String,
    pub(super) fill: bool,
    pub(super) smoothing: f64,
    pub(super) erase_strokes: bool,
    pub(super) opacity_mode: bool,
    pub(super) selection: Option<Selection>,
    gesture: Option<Gesture>,
    pub(super) slide: Option<Slide>,
    pub(super) text: Option<TextEdit>,
    pub(super) panel: Option<Panel>,
    /// The panel a press outside of it just closed.
    dismissed: Option<(Panel, At<Pixels>)>,
    pub(super) name: Entity<ComposerInput>,
    pub(super) layer_name: Entity<ComposerInput>,
    /// The layer, and its name, that `layer_name` was filled with.
    named: (u64, String),
    pub(super) hex: Entity<ComposerInput>,
    pub(super) drafts: Vec<Saved>,
    /// The draft whose deletion needs a second press.
    pub(super) remove: Option<String>,
    pub(super) png: bool,
    pub(super) zoom: f32,
    pub(super) pan: (f32, f32),
    dragging: Option<(At<Pixels>, (f32, f32))>,
    pub(super) space: bool,
    pub(super) manner: Manner,
    pub(super) pointer: Option<At<Pixels>>,
    pub(super) busy: bool,
    pub(super) problem: Option<String>,
    /// Whether the last close could not save.
    unsaved: bool,
    pub(super) replay: Option<Replay>,
    pub(super) stage: Rc<Cell<Bounds<Pixels>>>,
    pub(super) size_track: Rc<Cell<Bounds<Pixels>>>,
    pub(super) replay_track: Rc<Cell<Bounds<Pixels>>>,
    painter: Option<Painter>,
    /// Whether the picture is older than what it shows.
    stale: bool,
    pixels: (u32, u32),
    pub(super) picture: Option<Arc<RenderImage>>,
    /// Small pictures for the image panel, by layer.
    pub(super) thumbs: HashMap<u64, (Arc<engine::Image>, Arc<RenderImage>)>,
    checkpoint: Option<Task<()>>,
    _events: Vec<Subscription>,
}

fn field(text: &str, placeholder: &str, cx: &mut Context<Studio>) -> Entity<ComposerInput> {
    cx.new(|cx| {
        let mut input = ComposerInput::new(Draft::new(text), placeholder.to_owned(), cx);
        input.inherit_text_size();
        input
    })
}
/// A picture of the window from a painted one.
fn picture(mut pixels: Pixmap) -> Option<Arc<RenderImage>> {
    let (width, height) = (pixels.width(), pixels.height());
    // The window takes blue first; tiny-skia's multiplied alpha is what it wants.
    pixels.data_mut().chunks_exact_mut(4).for_each(|pixel| pixel.swap(0, 2));
    let image = image::RgbaImage::from_raw(width, height, pixels.take())?;
    Some(Arc::new(RenderImage::new([image::Frame::new(image)])))
}
/// What to tell the user about a failure of the board.
fn problem(error: &engine::Error, cx: &App) -> String {
    match error.kind {
        Kind::DraftLimit => t(cx, "sketchDraftLimit").into(),
        Kind::StorageLimit => t(cx, "sketchStorageLimit").into(),
        _ if error.message.is_empty() => t(cx, "sketchStorageFailed").into(),
        _ => error.message.clone(),
    }
}
/// The name of a draft that was given none.
fn untitled(cx: &App) -> String {
    format!("{} {}", t(cx, "sketchTitle"), chrono::Local::now().format("%Y-%m-%d %H:%M"))
}
fn file_name(name: &str) -> String {
    let safe = |c: char| if c.is_control() || r#"\/:*?"<>|"#.contains(c) { '-' } else { c };
    name.chars().map(safe).take(80).collect()
}
fn end(stroke: &Stroke) -> Point {
    let (x, y, width, height) = bounds(&stroke.points);
    match stroke.shape {
        Shape::Line | Shape::Arrow => *stroke.points.last().unwrap_or(&Point { x, y }),
        _ => Point { x: x + width, y: y + height },
    }
}
fn same(a: &Document, b: &Document, layer: u64) -> bool {
    let strokes = |doc: &Document| doc.layer(layer).map(|layer| layer.strokes.clone()).unwrap_or_default();
    let (a, b) = (strokes(a), strokes(b));
    a.len() == b.len() && a.iter().zip(&b).all(|(a, b)| Arc::ptr_eq(a, b) || a == b)
}

impl Studio {
    pub(super) fn new(
        hero: WeakEntity<Hero>,
        board: Arc<Board>,
        manner: Manner,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut watch = board.watch();
        let view = watch.borrow_and_update().clone();
        cx.spawn_in(window, async move |this, cx| {
            while watch.changed().await.is_ok() {
                let view = watch.borrow_and_update().clone();
                if this.update(cx, |this, cx| this.follow(view, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        let name = view.saved.as_ref().map_or(String::new(), |saved| saved.name.clone());
        let name = field(&name, t(cx, "sketchDraftName"), cx);
        let (layer_name, hex) = (field("", "", cx), field("#0088ff", "#0088ff", cx));
        let focus = cx.focus_handle();
        let events = vec![
            cx.on_focus_out(&focus, window, |this, _, _, cx| {
                this.space = false;
                cx.notify();
            }),
            cx.subscribe_in(&name, window, |this, _, event, window, cx| {
                if matches!(event, ComposerInputEvent::Submit { .. }) {
                    this.save(window, cx);
                }
            }),
            cx.subscribe_in(&layer_name, window, |this, _, event, window, cx| {
                if matches!(event, ComposerInputEvent::Submit { .. }) {
                    this.rename_layer(cx);
                    window.focus(&this.focus);
                }
            }),
            cx.subscribe(&hex, |this, input, event, cx| {
                let text = input.read(cx).draft().text().trim().to_lowercase();
                let color = format!("#{}", text.trim_start_matches('#'));
                let valid = color.len() == 7 && color[1..].bytes().all(|byte| byte.is_ascii_hexdigit());
                if valid && matches!(event, ComposerInputEvent::DraftChanged) && color != this.color {
                    this.pick_color(&color, cx);
                }
            }),
            cx.on_release(|this, cx| {
                this.board.end_edit();
                let thumbs = this.thumbs.drain().map(|(_, (_, image))| image);
                for image in this.picture.take().into_iter().chain(thumbs) {
                    cx.drop_image(image, None);
                }
            }),
        ];
        window.focus(&focus);
        let mut this = Self {
            hero,
            board,
            doc: view.doc.clone(),
            view: View::default(),
            focus,
            tool: TOOLS[1],
            widths: HashMap::new(),
            width: TOOLS[1].width,
            opacity: 100.,
            color: "#0088ff".into(),
            fill: false,
            smoothing: 0.,
            erase_strokes: false,
            opacity_mode: false,
            selection: None,
            gesture: None,
            slide: None,
            text: None,
            panel: None,
            dismissed: None,
            name,
            layer_name,
            named: (0, String::new()),
            hex,
            drafts: Vec::new(),
            remove: None,
            png: true,
            zoom: 1.,
            pan: (0., 0.),
            dragging: None,
            space: false,
            manner,
            pointer: None,
            busy: false,
            problem: None,
            unsaved: false,
            replay: None,
            stage: Rc::default(),
            size_track: Rc::default(),
            replay_track: Rc::default(),
            painter: Some(Painter::default()),
            stale: true,
            pixels: (0, 0),
            picture: None,
            thumbs: HashMap::new(),
            checkpoint: None,
            _events: events,
        };
        this.follow(view, cx);
        this
    }

    /// Shows what the board became.
    fn follow(&mut self, view: View, cx: &mut Context<Self>) {
        let moved = view.revision != self.view.revision;
        if view.run == RunState::Drawing {
            self.selection = None;
        }
        if let Some(problem) = view.problem.clone().filter(|_| view.problem != self.view.problem) {
            self.problem = Some(problem);
        }
        self.view = view;
        if self.gesture.is_none() && self.slide != Some(Slide::Size) {
            self.doc = self.view.doc.clone();
            if self.selected().is_none() {
                self.selection = None;
            }
        }
        if moved {
            self.unsaved = false;
            self.keep(cx);
        }
        self.sync_layer_name(cx);
        self.sync_thumbs(cx);
        self.repaint(cx);
        cx.notify();
    }
    fn refresh(&mut self, cx: &mut Context<Self>) {
        let view = self.board.watch().borrow().clone();
        self.follow(view, cx);
    }
    /// Keeps an unsaved board on disk once the user pauses.
    fn keep(&mut self, cx: &mut Context<Self>) {
        self.checkpoint = None;
        if !self.view.dirty || self.drawing() {
            return;
        }
        let (board, revision) = (self.board.clone(), self.view.revision);
        self.checkpoint = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(CHECKPOINT).await;
            let kept = aside(cx.background_executor(), ask(board, Act::Checkpoint { revision })).await;
            if kept.is_err() {
                let _ = this.update(cx, |this, cx| {
                    this.problem = Some(t(cx, "sketchRecoveryFailed").into());
                    cx.notify();
                });
            }
        }));
    }

    /// Whether an agent draws.
    pub(super) fn drawing(&self) -> bool {
        self.view.run == RunState::Drawing
    }
    /// Whether the user can change the board.
    pub(super) fn free(&self) -> bool {
        !self.drawing() && !self.busy
    }
    pub(super) fn selected(&self) -> Option<&Arc<Stroke>> {
        let selection = self.selection.as_ref()?;
        self.doc.layer(selection.layer)?.strokes.iter().find(|stroke| stroke.id == selection.id)
    }
    /// The lower right corner of what is selected, or the end of a line.
    pub(super) fn grip(&self) -> Option<Point> {
        self.selected().map(|stroke| end(stroke))
    }

    // Painting.

    /// Where the canvas is in the window.
    pub(super) fn canvas(&self) -> Bounds<Pixels> {
        let stage = self.stage.get();
        let ratio = self.doc.width as f32 / self.doc.height as f32;
        let width = f32::from(stage.size.width).min(f32::from(stage.size.height) * ratio).max(1.) * self.zoom;
        let size = gpui::size(gpui::px(width), gpui::px(width / ratio));
        let center = stage.center() + point(gpui::px(self.pan.0), gpui::px(self.pan.1));
        Bounds { origin: point(center.x - size.width / 2., center.y - size.height / 2.), size }
    }
    /// Paints again when the canvas is shown much larger or smaller.
    pub(super) fn fit_pixels(&mut self, window: &Window, cx: &mut Context<Self>) {
        let shown = f32::from(self.canvas().size.width) * window.scale_factor();
        let scale = 2_f32.powf(((shown / self.doc.width as f32).max(0.05).log2() * 2.).ceil() / 2.);
        let scale = scale.min(MAX_SIDE / self.doc.width.max(self.doc.height) as f32);
        let pixels = ((self.doc.width as f32 * scale).round() as u32, (self.doc.height as f32 * scale).round() as u32);
        if f32::from(self.stage.get().size.width) > 0. && pixels != self.pixels {
            self.pixels = pixels;
            self.repaint(cx);
        }
    }
    /// One picture is painted at a time; changes meanwhile make one more.
    fn repaint(&mut self, cx: &mut Context<Self>) {
        self.stale = true;
        if self.pixels.0 == 0 {
            return;
        }
        let Some(mut painter) = self.painter.take() else { return };
        self.stale = false;
        let (doc, moving) = match &self.replay {
            Some(replay) => engine::frame(&replay.plan, replay.time),
            None => (
                self.doc.clone(),
                self.gesture.as_ref().filter(|gesture| !matches!(gesture, Gesture::Erase { .. })).map(Gesture::layer),
            ),
        };
        let (width, height) = self.pixels;
        let board = self.board.clone();
        cx.spawn(async move |this, cx| {
            let work = async move {
                let painted = painter.paint(&doc, width, height, moving).and_then(picture);
                (painter, painted)
            };
            let (painter, painted) = aside(cx.background_executor(), work).await;
            // Layers painted without some letters are painted again with them.
            let relettered = reach::letters(board).await;
            let _ = this.update(cx, |this, cx| {
                this.painter = Some(if relettered { Painter::default() } else { painter });
                this.stale |= relettered;
                if let Some(old) = painted.and_then(|painted| this.picture.replace(painted)) {
                    cx.drop_image(old, None);
                }
                if this.stale {
                    this.repaint(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }
    fn sync_thumbs(&mut self, cx: &mut Context<Self>) {
        let pictures: HashMap<_, _> =
            self.doc.layers.iter().filter_map(|layer| Some((layer.id, layer.image.clone()?))).collect();
        let gone: Vec<_> = self
            .thumbs
            .iter()
            .filter(|(id, (image, _))| pictures.get(id).is_none_or(|now| !Arc::ptr_eq(now, image)))
            .map(|(id, _)| *id)
            .collect();
        for (_, (_, image)) in gone.into_iter().filter_map(|id| self.thumbs.remove_entry(&id)) {
            cx.drop_image(image, None);
        }
        for (id, image) in pictures {
            if !self.thumbs.contains_key(&id)
                && let Some(small) = image.pixels().and_then(|pixels| thumbnail(pixels))
            {
                self.thumbs.insert(id, (image, small));
            }
        }
    }

    // The pointer.

    fn locate(&self, at: At<Pixels>) -> Point {
        let canvas = self.canvas();
        let part = |at: Pixels, from: Pixels, length: Pixels| f64::from((at - from) / length).clamp(0., 1.);
        Point {
            x: part(at.x, canvas.origin.x, canvas.size.width),
            y: part(at.y, canvas.origin.y, canvas.size.height),
        }
    }
    /// Closes the panel a press was outside of.
    pub(super) fn dismiss(&mut self, at: At<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(panel) = self.panel.take() {
            self.leave_panel(panel, window, cx);
            self.dismissed = Some((panel, at));
            cx.notify();
        }
    }
    fn leave_panel(&mut self, panel: Panel, window: &mut Window, cx: &mut Context<Self>) {
        self.remove = None;
        // A field that is gone would keep every key to itself.
        if self.text.is_none() {
            window.focus(&self.focus);
        }
        if panel == Panel::Layers {
            self.rename_layer(cx);
        }
    }
    /// Opens or closes a panel from its button.
    pub(super) fn toggle(&mut self, panel: Panel, at: At<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        // The press that reached the button may have closed it already.
        if self.dismissed.take() == Some((panel, at)) {
            return;
        }
        if let Some(open) = self.panel.take() {
            self.leave_panel(open, window, cx);
            if open == panel {
                cx.notify();
                return;
            }
        }
        self.panel = Some(panel);
        if panel == Panel::Files {
            self.read_drafts(cx);
            window.focus(&self.name.read(cx).focus_handle(cx));
        }
        cx.notify();
    }

    pub(super) fn press(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus);
        // The root would take the focus back from a text this press opens.
        window.prevent_default();
        // A press that closes a panel leaves no dot.
        if self.dismissed.take().is_some_and(|(_, at)| at == event.position) || self.gesture.is_some() {
            return;
        }
        if event.button == MouseButton::Middle || self.space {
            self.dragging = Some((event.position, self.pan));
            return;
        }
        if self.text.is_some() {
            self.finish_text(window, cx);
            return;
        }
        if !self.free() || self.replay.is_some() || !self.canvas().contains(&event.position) {
            return;
        }
        let at = self.locate(event.position);
        match self.tool.shape {
            None => self.take(at, event, window, cx),
            Some(Shape::Text) => self.write(Place::New(at), "", window, cx),
            Some(shape) => self.draw(shape, at, cx),
        }
        cx.notify();
    }
    /// Selects and takes hold of what is under the pointer.
    fn take(&mut self, at: Point, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let canvas = self.canvas().size;
        if let Some((stroke, grip)) = self.selected().cloned().zip(self.grip()) {
            let away = f32::from(canvas.width) * (grip.x - at.x) as f32;
            if away.hypot(f32::from(canvas.height) * (grip.y - at.y) as f32) < GRIP && self.board.begin_edit() {
                let handle =
                    if matches!(stroke.shape, Shape::Line | Shape::Arrow) { Handle::End } else { Handle::Size };
                let layer = self.selection.as_ref().map_or(0, |selection| selection.layer);
                self.gesture = Some(Gesture::Change { layer, object: stroke, start: at, handle });
                return;
            }
        }
        let (width, height) = (f64::from(self.doc.width), f64::from(self.doc.height));
        let hit = self.doc.layers.iter().rev().filter(|layer| layer.visible).find_map(|layer| {
            let touched =
                |stroke: &&Arc<Stroke>| stroke.shape != Shape::Eraser && stroke_hit(stroke, at, REACH, width, height);
            Some((layer.id, layer.strokes.iter().rev().find(touched)?.clone()))
        });
        self.selection = hit.as_ref().map(|(layer, stroke)| Selection { layer: *layer, id: stroke.id.clone() });
        let Some((layer, object)) = hit else { return };
        if event.click_count == 2 && object.shape == Shape::Text {
            self.edit_text(window, cx);
        } else if self.board.begin_edit() {
            self.gesture = Some(Gesture::Change { layer, object, start: at, handle: Handle::Object });
        }
    }
    fn draw(&mut self, shape: Shape, at: Point, cx: &mut Context<Self>) {
        self.selection = None;
        let layer = self.doc.active;
        let erase = shape == Shape::Eraser && self.erase_strokes;
        let points: usize = self.doc.layers.iter().flat_map(|layer| &layer.strokes).map(|s| s.points.len()).sum();
        let refused = if !self.doc.layer(layer).is_some_and(|layer| layer.visible) {
            Some("sketchHiddenLayer")
        } else if !erase && self.doc.stroke_count() >= MAX_STROKES || shape != Shape::Eraser && points >= MAX_POINTS {
            Some("sketchLimit")
        } else {
            None
        };
        self.problem = refused.map(|key| t(cx, key).to_owned());
        if refused.is_some() || !self.board.begin_edit() {
            return;
        }
        if erase {
            self.gesture = Some(Gesture::Erase { layer, last: at });
        } else if let Some(layer) = self.doc.layer_mut(layer) {
            let pen = shape == Shape::Pen;
            layer.strokes.push(Arc::new(Stroke {
                id: uuid::Uuid::new_v4().to_string(),
                text: None,
                shape,
                color: self.color.clone(),
                width: self.width,
                opacity: self.opacity / 100.,
                fill: self.fill && matches!(shape, Shape::Rectangle | Shape::Circle),
                gradient: None,
                blur: None,
                blend: None,
                clip: None,
                brush: if pen { self.tool.brush } else { Brush::Pen },
                pressure: Some(1.),
                brush_version: pen.then_some(2),
                points: vec![at],
            }));
            self.gesture = Some(Gesture::Draw { layer: layer.id });
        }
        self.drag_to(at, false, cx);
    }
    fn drag_to(&mut self, at: Point, straight: bool, cx: &mut Context<Self>) {
        let Some(gesture) = self.gesture.as_mut() else { return };
        if let Err(error) = gesture.update(&mut self.doc, at, self.width, straight) {
            self.problem = Some(error);
        }
        self.repaint(cx);
    }
    pub(super) fn drag(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.pointer = Some(event.position);
        if let Some((from, pan)) = self.dragging {
            let by = event.position - from;
            self.pan = (pan.0 + f32::from(by.x), pan.1 + f32::from(by.y));
        } else if self.slide.is_some() {
            self.slide_to(event.position, cx);
        } else if self.gesture.is_some() {
            self.drag_to(self.locate(event.position), event.modifiers.shift, cx);
        }
        // The pointer left the window and came back without its button.
        if event.pressed_button.is_none() {
            self.drop_hold(cx);
        }
        cx.notify();
    }
    pub(super) fn release(&mut self, event: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.gesture.is_some() {
            self.drag_to(self.locate(event.position), event.modifiers.shift, cx);
        }
        self.drop_hold(cx);
    }
    /// Ends whatever the pointer held, and gives the board the result.
    fn drop_hold(&mut self, cx: &mut Context<Self>) {
        self.dragging = None;
        if let Some(slide) = self.slide.take()
            && slide == Slide::Size
        {
            let layer = self.selection.as_ref().map(|selection| selection.layer);
            self.settle(layer.is_some_and(|layer| !same(&self.doc, &self.view.doc, layer)), cx);
        }
        let Some(gesture) = self.gesture.take() else { return };
        let layer = gesture.layer();
        let mut changed = !same(&self.doc, &self.view.doc, layer);
        if let Gesture::Draw { .. } = gesture
            && let Some(strokes) = self.doc.layer_mut(layer).map(|layer| &mut layer.strokes)
            && let Some(stroke) = strokes.last_mut().map(Arc::make_mut)
        {
            let corners = matches!(stroke.shape, Shape::Line | Shape::Arrow | Shape::Rectangle | Shape::Circle);
            let (_, _, width, height) = bounds(&stroke.points);
            if corners && width.max(height) * f64::from(engine::SIZE) < 2. {
                // A click with a shape tool draws nothing.
                strokes.pop();
                changed = false;
            } else if corners {
                self.selection = Some(Selection { layer, id: stroke.id.clone() });
                self.choose(SELECT, cx);
            } else if stroke.shape == Shape::Pen {
                stroke.points = smooth(&stroke.points, self.smoothing);
            }
        }
        self.settle(changed, cx);
    }
    /// Ends a change that only this window has seen.
    fn settle(&mut self, changed: bool, cx: &mut Context<Self>) {
        if changed {
            self.commit(self.doc.clone(), cx);
        }
        self.board.end_edit();
        self.refresh(cx);
    }
    fn commit(&mut self, doc: Document, cx: &mut Context<Self>) {
        self.problem = self.board.commit(self.view.revision, doc).err().map(|error| problem(&error, cx));
    }
    pub(super) fn scroll(&mut self, event: &ScrollWheelEvent, cx: &mut Context<Self>) {
        let by = event.delta.pixel_delta(gpui::px(16.));
        if event.modifiers.alt || event.modifiers.platform {
            self.zoom_by(1.0025_f32.powf(f32::from(by.y)), cx);
        } else if self.zoom > 1. {
            self.pan = (self.pan.0 + f32::from(by.x), self.pan.1 + f32::from(by.y));
            cx.notify();
        }
    }
    pub(super) fn zoom_by(&mut self, factor: f32, cx: &mut Context<Self>) {
        self.zoom = (self.zoom * factor).clamp(0.25, 8.);
        cx.notify();
    }
    pub(super) fn reset_view(&mut self, cx: &mut Context<Self>) {
        (self.zoom, self.pan) = (1., (0., 0.));
        cx.notify();
    }

    // Tools.

    pub(super) fn choose(&mut self, tool: Tool, cx: &mut Context<Self>) {
        if self.tool.shape.is_some() {
            self.widths.insert(self.tool.name, self.width);
        }
        if tool.shape.is_some() {
            self.width = self.widths.get(tool.name).copied().unwrap_or(tool.width);
            self.selection = None;
        }
        self.tool = tool;
        cx.notify();
    }
    pub(super) fn pick_color(&mut self, color: &str, cx: &mut Context<Self>) {
        self.color = color.to_owned();
        if self.hex.read(cx).draft().text() != color && self.panel != Some(Panel::Color) {
            self.hex.update(cx, |input, cx| input.set_draft(Draft::new(color), cx));
        }
        self.change_object("update", json!({"color":color}), cx);
        cx.notify();
    }
    /// The document with the selected object changed.
    fn with_object(&self, action: &str, patch: Value) -> Option<Result<Document, String>> {
        let selection = self.selected().and(self.selection.as_ref())?;
        let command = json!([{"op":"object","layer":selection.layer,"id":selection.id,"action":action,"patch":patch}]);
        Some(engine::apply(&self.doc, &command, &mut Report::default()))
    }
    pub(super) fn change_object(&mut self, action: &str, patch: Value, cx: &mut Context<Self>) {
        if !self.free() {
            return;
        }
        match self.with_object(action, patch) {
            Some(Ok(doc)) => {
                self.commit(doc, cx);
                self.refresh(cx);
            }
            Some(Err(error)) => {
                self.problem = Some(error);
                cx.notify();
            }
            None => (),
        }
    }
    /// The value the slider shows, its range, and whether it is an opacity.
    pub(super) fn size(&self) -> (f64, (f64, f64), bool) {
        let selected = self.selected();
        if self.opacity_mode && self.tool.shape != Some(Shape::Eraser) {
            (selected.map_or(self.opacity, |stroke| stroke.opacity * 100.), (5., 100.), true)
        } else {
            (selected.map_or(self.width, |stroke| stroke.width), (*WIDTHS.start(), *WIDTHS.end()), false)
        }
    }
    fn set_size(&mut self, value: f64, cx: &mut Context<Self>) {
        let opacity = self.size().2;
        if self.selected().is_some() {
            let patch = if opacity { json!({"opacity":value / 100.}) } else { json!({"width":value}) };
            if self.slide.is_none() {
                return self.change_object("update", patch, cx);
            }
            if let Some(Ok(doc)) = self.with_object("update", patch) {
                self.doc = doc;
                self.repaint(cx);
            }
        } else if opacity {
            self.opacity = value;
        } else {
            self.width = value;
        }
        cx.notify();
    }
    pub(super) fn grab_slider(&mut self, slide: Slide, at: At<Pixels>, cx: &mut Context<Self>) {
        if slide == Slide::Size && (!self.free() || !self.board.begin_edit()) {
            return;
        }
        self.slide = Some(slide);
        self.slide_to(at, cx);
    }
    fn slide_to(&mut self, at: At<Pixels>, cx: &mut Context<Self>) {
        let part = |track: &Cell<Bounds<Pixels>>| {
            let track = track.get();
            f64::from((at.x - track.origin.x) / track.size.width.max(gpui::px(1.))).clamp(0., 1.)
        };
        match self.slide {
            Some(Slide::Size) => {
                let (_, (low, high), _) = self.size();
                self.set_size((low + (high - low) * part(&self.size_track)).round(), cx);
            }
            Some(Slide::Replay) => {
                let part = part(&self.replay_track);
                if let Some(replay) = self.replay.as_mut() {
                    replay.time = replay.length() * part;
                    replay.playing = false;
                }
                self.repaint(cx);
            }
            None => (),
        }
        cx.notify();
    }

    // Text.

    pub(super) fn edit_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.selected().and_then(|stroke| stroke.text.clone()).unwrap_or_default();
        if let Some(selection) = self.selection.clone() {
            self.write(Place::Object(selection), &text, window, cx);
        }
    }
    fn write(&mut self, place: Place, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        if !self.free() || !self.board.begin_edit() {
            return;
        }
        let input = field(text, "", cx);
        let events = cx.subscribe_in(&input, window, |this, input, event, window, cx| match event {
            ComposerInputEvent::Submit { modified: true } => this.finish_text(window, cx),
            ComposerInputEvent::Submit { .. } => input.update(cx, |input, cx| input.insert_text("\n", cx)),
            ComposerInputEvent::DraftChanged => cx.notify(),
        });
        window.focus(&input.read(cx).focus_handle(cx));
        self.text = Some(TextEdit { input, place, _events: events });
        cx.notify();
    }
    pub(super) fn cancel_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.text.take().is_some() {
            self.board.end_edit();
            window.focus(&self.focus);
            cx.notify();
        }
    }
    pub(super) fn finish_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = self.text.take() else { return };
        window.focus(&self.focus);
        self.board.end_edit();
        let text: String = edit.input.read(cx).draft().text().chars().take(MAX_TEXT).collect();
        if text.trim().is_empty() {
            cx.notify();
            return;
        }
        match edit.place {
            Place::Object(selection) => {
                self.selection = Some(selection);
                self.change_object("update", json!({"text":text}), cx);
            }
            Place::New(at) => {
                let id = uuid::Uuid::new_v4().to_string();
                let command = json!([{"op":"stroke","id":id,"shape":"text","text":text,"color":self.color,
                    "width":self.width.max(24.),"points":new_text_bounds(at)}]);
                match engine::apply(&self.doc, &command, &mut Report::default()) {
                    Ok(doc) => {
                        let layer = doc.active;
                        self.commit(doc, cx);
                        self.selection = Some(Selection { layer, id });
                        self.refresh(cx);
                    }
                    Err(error) => self.problem = Some(error),
                }
            }
        }
        self.choose(SELECT, cx);
    }

    // The board.

    /// Runs one change of the board, at once where the board is in this process.
    fn act(&mut self, act: Act, cx: &mut Context<Self>) {
        if !self.free() || self.gesture.is_some() || self.text.is_some() {
            return;
        }
        let mut asked = Box::pin(ask(self.board.clone(), act));
        if let Some(done) = asked.as_mut().now_or_never() {
            return self.acted(done, cx);
        }
        cx.spawn(async move |this, cx| {
            let done = asked.await;
            let _ = this.update(cx, |this, cx| this.acted(done, cx));
        })
        .detach();
    }
    fn acted(&mut self, done: Result<Value, engine::Error>, cx: &mut Context<Self>) {
        self.problem = done.err().map(|error| problem(&error, cx));
        self.refresh(cx);
    }
    pub(super) fn undo(&mut self, cx: &mut Context<Self>) {
        self.act(Act::Undo, cx);
    }
    pub(super) fn redo(&mut self, cx: &mut Context<Self>) {
        self.act(Act::Redo, cx);
    }
    pub(super) fn change_layer(&mut self, action: LayerAction, id: u64, cx: &mut Context<Self>) {
        self.rename_layer(cx);
        self.act(Act::Layer { action, id, value: Value::Null }, cx);
    }
    /// Gives the active layer the name in its field.
    fn rename_layer(&mut self, cx: &mut Context<Self>) {
        let name = self.layer_name.read(cx).draft().text().trim().to_owned();
        let (id, old) = self.named.clone();
        if name != old && self.doc.layer(id).is_some() {
            self.named.1 = name.clone();
            self.act(Act::Layer { action: LayerAction::Rename, id, value: json!(name) }, cx);
        }
    }
    fn sync_layer_name(&mut self, cx: &mut Context<Self>) {
        let Some(layer) = self.doc.layer(self.doc.active) else { return };
        let now = (layer.id, layer.name.clone());
        if self.named != now {
            self.layer_name.update(cx, |input, cx| input.set_draft(Draft::new(&now.1), cx));
            self.named = now;
        }
    }
    pub(super) fn resize(&mut self, ratio: &str, cx: &mut Context<Self>) {
        self.panel = None;
        let mut doc = self.doc.clone();
        if !self.free() || doc.resize(ratio).is_err() || doc.ratio == self.doc.ratio {
            cx.notify();
            return;
        }
        self.commit(doc, cx);
        self.refresh(cx);
    }

    /// Works with files in the background, with the board held meanwhile.
    fn work<F: Future<Output = Result<(), engine::Error>> + Aside + 'static>(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        work: impl FnOnce(Arc<Board>) -> F,
        then: impl FnOnce(&mut Self, bool, &mut Window, &mut Context<Self>) + 'static,
    ) {
        if !self.free() || self.gesture.is_some() || self.text.is_some() || !self.board.begin_edit() {
            return;
        }
        (self.busy, self.problem) = (true, None);
        cx.notify();
        let (board, work) = (self.board.clone(), work(self.board.clone()));
        cx.spawn_in(window, async move |this, cx| {
            let held = async move {
                let done = work.await;
                board.end_edit();
                done
            };
            let done = aside(cx.background_executor(), held).await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = false;
                this.problem = done.as_ref().err().map(|error| problem(error, cx));
                this.refresh(cx);
                then(this, done.is_ok(), window, cx);
                cx.notify();
            });
        })
        .detach();
    }
    /// `work` that is one act.
    fn file(
        &mut self,
        act: Act,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, bool, &mut Window, &mut Context<Self>) + 'static,
    ) {
        self.work(window, cx, |board| async move { ask(board, act).await.map(drop) }, then);
    }
    fn read_drafts(&mut self, cx: &mut Context<Self>) {
        let board = self.board.clone();
        cx.spawn(async move |this, cx| {
            let Ok(drafts) = aside(cx.background_executor(), ask(board, Act::Drafts)).await else { return };
            let _ = this.update(cx, |this, cx| {
                this.drafts = serde_json::from_value(drafts).unwrap_or_default();
                cx.notify();
            });
        })
        .detach();
    }
    fn show_name(&mut self, cx: &mut Context<Self>) {
        let name = self.view.saved.as_ref().map_or(String::new(), |saved| saved.name.clone());
        self.name.update(cx, |input, cx| input.set_draft(Draft::new(&name), cx));
    }
    pub(super) fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.name.read(cx).draft().text().trim().chars().take(60).collect::<String>();
        let save = Act::Save { name: Some(name).filter(|name| !name.is_empty()), untitled: untitled(cx) };
        self.file(save, window, cx, |this, _, _, cx| {
            this.read_drafts(cx);
            this.show_name(cx);
        });
    }
    pub(super) fn fresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.file(Act::Fresh { untitled: untitled(cx) }, window, cx, Self::show_other);
    }
    pub(super) fn load(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.file(Act::Load { id, untitled: untitled(cx) }, window, cx, Self::show_other);
    }
    fn show_other(&mut self, done: bool, window: &mut Window, cx: &mut Context<Self>) {
        if done {
            (self.panel, self.selection) = (None, None);
            self.show_name(cx);
            window.focus(&self.focus);
        }
    }
    pub(super) fn delete(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.remove.as_ref() != Some(&id) {
            self.remove = Some(id);
            cx.notify();
            return;
        }
        self.remove = None;
        self.file(Act::Delete { id }, window, cx, |this, _, _, cx| this.read_drafts(cx));
    }
    pub(super) fn import(&mut self, files: Vec<File>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(file) = files.into_iter().next() else { return };
        let untitled = untitled(cx);
        self.work(
            window,
            cx,
            move |board| async move {
                let bytes = platform::file_bytes(&file).await.unwrap_or_default();
                ask(board, Act::Import { name: file.name(), bytes, untitled }).await.map(drop)
            },
            |this, done, _, cx| {
                if done && this.panel == Some(Panel::Files) {
                    this.panel = None;
                    this.show_name(cx);
                }
            },
        );
    }
    pub(super) fn pick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(picked) = platform::pick_files(cx) else { return };
        cx.spawn_in(window, async move |this, cx| {
            let files = picked.await;
            let _ = this.update_in(cx, |this, window, cx| this.import(files, window, cx));
        })
        .detach();
    }

    /// The drawing as a PNG of its own size.
    fn png(doc: &Document) -> Result<Vec<u8>, engine::Error> {
        let painted = Painter::default().paint(doc, doc.width, doc.height, None);
        painted.and_then(|painted| painted.encode_png().ok()).ok_or_else(|| "PNG".into())
    }
    pub(super) fn download(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (doc, png) = (self.doc.clone(), self.png);
        let name = self.view.saved.as_ref().map_or("sketch".to_owned(), |saved| file_name(&saved.name));
        self.work(
            window,
            cx,
            move |_| async move {
                let (bytes, ending, media) = if png {
                    (Self::png(&doc)?, "png", "image/png")
                } else {
                    (engine::encode(&doc).into_bytes(), "dsh-sketch.json", "application/json")
                };
                let blob = platform::blob_from_bytes(&bytes, media).ok_or("PNG")?;
                Ok(platform::save_blob(&format!("{name}.{ending}"), &blob)?)
            },
            |this, done, _, _| {
                if done {
                    this.panel = None;
                }
            },
        );
    }
    /// Puts the drawing in the composer, saves it and closes the window.
    pub(super) fn attach(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (doc, untitled) = (self.doc.clone(), untitled(cx));
        let (send, sent) = std::sync::mpsc::channel();
        self.work(
            window,
            cx,
            move |board| async move {
                let _ = send.send(Self::png(&doc)?);
                // The drawing is attached even when its draft cannot be saved.
                let _ = ask(board, Act::SaveIfChanged { untitled }).await;
                Ok(())
            },
            move |this, _, window, cx| {
                let file = sent
                    .try_recv()
                    .ok()
                    .and_then(|bytes| platform::file_from_bytes("sketch-reference.png", "image/png", bytes));
                let attached = file.is_some_and(|file| {
                    let added = this.hero.update(cx, |hero, cx| hero.add_files(vec![file], window, cx));
                    added.unwrap_or(false)
                });
                if attached {
                    this.leave(window, cx);
                } else {
                    this.problem = Some(t(cx, "sketchFailed").into());
                }
            },
        );
    }
    pub(super) fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // What an agent draws is kept by its own calls. A second press leaves
        // a board that could not be saved; its checkpoint stays.
        if self.drawing() || self.unsaved {
            return self.leave(window, cx);
        }
        self.cancel_text(window, cx);
        self.rename_layer(cx);
        self.file(Act::SaveIfChanged { untitled: untitled(cx) }, window, cx, |this, done, window, cx| {
            this.unsaved = !done;
            if done {
                this.leave(window, cx);
            }
        });
    }
    fn leave(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let _ = self.hero.update(cx, |hero, cx| hero.sketch_closed(window, cx));
    }

    // Replay.

    pub(super) fn open_replay(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.free() {
            return;
        }
        self.panel = None;
        self.play(1, window, cx);
    }
    /// Plays from the start at one of the `SPEEDS`.
    pub(super) fn play(&mut self, speed: usize, window: &mut Window, cx: &mut Context<Self>) {
        let mut asked = Box::pin(reach::versions(self.board.clone()));
        if let Some(versions) = asked.as_mut().now_or_never() {
            return self.start(versions, speed, window, cx);
        }
        cx.spawn_in(window, async move |this, cx| {
            let versions = asked.await;
            let _ = this.update_in(cx, |this, window, cx| this.start(versions, speed, window, cx));
        })
        .detach();
    }
    fn start(&mut self, versions: Vec<Document>, speed: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some((last, before)) = versions.split_last() else { return };
        let plan = engine::plan(before, last, SPEEDS[speed].1);
        let ticking = self.replay.as_ref().is_some_and(|replay| replay.playing);
        self.replay = Some(Replay { plan, time: 0., playing: true, speed });
        self.repaint(cx);
        if !ticking {
            self.tick(window, cx);
        }
        cx.notify();
    }
    pub(super) fn toggle_replay(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(replay) = self.replay.as_mut() else { return };
        replay.playing ^= true;
        if replay.playing {
            if replay.time >= replay.length() {
                replay.time = 0.;
            }
            self.tick(window, cx);
        }
        cx.notify();
    }
    fn tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        const FRAME: std::time::Duration = std::time::Duration::from_millis(33);
        cx.spawn_in(window, async move |this, cx| {
            let mut last = gpui::Instant::now();
            loop {
                cx.background_executor().timer(FRAME).await;
                let passed = last.elapsed().as_secs_f64() * 1000.;
                last = gpui::Instant::now();
                let going = this.update(cx, |this, cx| {
                    let Some(replay) = this.replay.as_mut().filter(|replay| replay.playing) else { return false };
                    replay.time = (replay.time + passed).min(replay.length());
                    replay.playing = replay.time < replay.length();
                    let playing = replay.playing;
                    this.repaint(cx);
                    cx.notify();
                    playing
                });
                if !going.unwrap_or(false) {
                    break;
                }
            }
        })
        .detach();
    }
    pub(super) fn close_replay(&mut self, cx: &mut Context<Self>) {
        self.replay = None;
        self.repaint(cx);
        cx.notify();
    }

    // Keys.

    fn typing(&self, window: &Window, cx: &App) -> bool {
        let text = self.text.as_ref().map(|edit| &edit.input);
        [&self.name, &self.layer_name, &self.hex]
            .into_iter()
            .chain(text)
            .any(|input| input.read(cx).focus_handle(cx).is_focused(window))
    }
    pub(super) fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let mods = event.keystroke.modifiers;
        if key == "escape" {
            cx.stop_propagation();
            if self.gesture.take().is_some() {
                self.settle(false, cx);
            } else if self.text.is_some() {
                self.cancel_text(window, cx);
            } else if let Some(panel) = self.panel.take() {
                self.leave_panel(panel, window, cx);
                cx.notify();
            } else if self.replay.is_some() {
                self.close_replay(cx);
            } else {
                self.close(window, cx);
            }
            return;
        }
        // A text field gets its keys only when nothing stops them here.
        if self.typing(window, cx) {
            return;
        }
        // Nothing below the board reacts to its keys.
        cx.stop_propagation();
        if self.replay.is_some() {
            if key == "space" {
                self.toggle_replay(window, cx);
            }
            return;
        }
        if self.busy || self.gesture.is_some() || !self.manner.shortcuts {
            return;
        }
        let command = mods.platform || mods.control;
        if !command && !mods.alt {
            match self.manner.action(key) {
                Some("pan") => self.space = true,
                Some("zoomIn") => self.zoom_by(1.2, cx),
                Some("zoomOut") => self.zoom_by(1. / 1.2, cx),
                Some("fit") => self.reset_view(cx),
                Some(name) if self.free() => {
                    if let Some(tool) = TOOLS.iter().chain(&SHAPES).find(|tool| tool.name == name) {
                        self.choose(*tool, cx);
                    }
                }
                _ => (),
            }
            let step = match key {
                "[" => -2.,
                "]" => 2.,
                _ => 0.,
            };
            if step != 0. && self.free() {
                let width = self.selected().map_or(self.width, |stroke| stroke.width);
                let mode = std::mem::replace(&mut self.opacity_mode, false);
                self.set_size((width + step).clamp(*WIDTHS.start(), *WIDTHS.end()), cx);
                self.opacity_mode = mode;
            }
            if matches!(key, "delete" | "backspace") {
                self.change_object("delete", json!({}), cx);
            }
        } else if command {
            match key {
                "z" if mods.shift => self.redo(cx),
                "z" => self.undo(cx),
                "y" => self.redo(cx),
                "s" => self.save(window, cx),
                "v" => {
                    let files = platform::clipboard_files(cx);
                    self.import(files, window, cx);
                }
                _ => (),
            }
        }
        cx.notify();
    }
    pub(super) fn key_up(&mut self, event: &KeyUpEvent, cx: &mut Context<Self>) {
        if self.manner.action(&event.keystroke.key) == Some("pan") {
            self.space = false;
            cx.notify();
        }
    }
    /// Gives an action the key that was pressed in its box.
    pub(super) fn assign(&mut self, index: usize, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let mods = event.keystroke.modifiers;
        if event.keystroke.key == "escape" || mods.platform || mods.control || mods.alt {
            return;
        }
        cx.stop_propagation();
        if self.manner.assign(index, &event.keystroke.key) {
            self.keep_manner(cx);
        }
    }
    pub(super) fn toggle_shortcuts(&mut self, cx: &mut Context<Self>) {
        self.manner.shortcuts ^= true;
        self.keep_manner(cx);
    }
    fn keep_manner(&mut self, cx: &mut Context<Self>) {
        let manner = self.manner.clone();
        let _ = self.hero.update(cx, |hero, _| hero.sketch.manner = manner);
        cx.notify();
    }
}

/// A picture of at most 180 by 130 pixels.
fn thumbnail(pixels: &Pixmap) -> Option<Arc<RenderImage>> {
    let scale = (180. / pixels.width() as f32).min(130. / pixels.height() as f32).min(1.);
    let side = |length: u32| ((length as f32 * scale) as u32).max(1);
    let source = image::RgbaImage::from_raw(pixels.width(), pixels.height(), pixels.data().to_vec())?;
    let (width, height) = (side(pixels.width()), side(pixels.height()));
    let mut small = image::imageops::thumbnail(&source, width, height);
    small.pixels_mut().for_each(|pixel| pixel.0.swap(0, 2));
    Some(Arc::new(RenderImage::new([image::Frame::new(small)])))
}

#[cfg(test)]
mod tests {
    use super::*;

    // sketch-shortcuts.js
    #[test]
    fn own_keys_come_before_the_fixed_ones() {
        let mut manner = Manner::default();
        assert_eq!((manner.action("b"), manner.action("v"), manner.action("x")), (Some("pen"), Some("select"), None));
        assert!(!manner.assign(0, "e"), "taken");
        assert!(!manner.assign(0, "["), "sizes");
        assert!(!manner.assign(0, "enter"));
        assert!(manner.assign(0, "v"));
        assert_eq!((manner.action("v"), manner.action("b")), (Some("pen"), None));
    }

    #[test]
    fn a_download_is_named_after_its_draft() {
        assert_eq!(file_name("a/b:c\u{7}"), "a-b-c-");
        assert_eq!(file_name(&"x".repeat(90)).len(), 80);
    }

    #[test]
    fn a_picture_has_blue_first() {
        let mut pixels = Pixmap::new(2, 1).unwrap();
        pixels.data_mut()[..4].copy_from_slice(&[255, 10, 20, 255]);
        let shown = picture(pixels).unwrap();
        assert_eq!(&shown.as_bytes(0).unwrap()[..4], &[20, 10, 255, 255]);
    }
}
