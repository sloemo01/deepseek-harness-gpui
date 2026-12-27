//! The tools of the full-size preview: zoom and pan, the pen and the numbered
//! notes, the toolbar, and handing the picture to the composer.

use std::time::Duration;

use dsh_client_ui_core::spring::{Instant, Spring};
use dsh_ui_prelude::{
    ActiveTheme, Localize,
    components::hairline,
    hint::{Side, hint},
    icon,
    metrics::radius,
};
use gpui::{
    AnyElement, App, Bounds, Context, CursorStyle, Div, Focusable, FontWeight, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, PinchEvent, Pixels, Point, ScrollDelta,
    ScrollWheelEvent, SharedString, Stateful, Window, canvas, div, prelude::*, px, size,
};

use super::{
    Hero,
    codex::t,
    image_edits::{self, Wish},
    image_ink::{self, COLORS, Tool, WIDTHS},
    image_tools,
    menu,
    lightbox::{Lightbox, Shown},
    message_images::Loaded,
    motion, photo,
};

const NS: &str = "conversation";
const VIEWER_MENU: &str = "image-viewer-menu";
/// Room kept clear around the picture.
const MARGIN: f32 = 40.0;
/// Space between the toolbar and the window's bottom edge.
const BAR_BOTTOM: f32 = 24.0;
/// Height the toolbar takes at the bottom, with the space around it.
pub(super) const BAR_SPACE: f32 = 84.0;
/// Width of the notes panel while marks exist.
const PANEL: f32 = 320.0;
/// Most a picture is magnified, relative to its actual size.
const MAX_SCALE: f32 = 8.0;
/// Pointer travel, in pixels, past which a press is a drag rather than a click.
const DRAG_SLOP: f32 = 3.0;
/// Factor of one step of the zoom buttons and keys.
const ZOOM_STEP: f32 = 1.4;
/// Seconds a step of the zoom takes.
const ZOOM_GLIDE: f32 = 0.3;
/// Sideways finger travel that steps to the next picture, and the rest after
/// which fingers start anew.
const SWIPE: f32 = 40.0;
const SWIPE_REST: Duration = Duration::from_millis(160);
/// Brush widths of the eraser, in hundredths of the short edge.
const BRUSH: std::ops::RangeInclusive<u8> = 1..=15;
/// Space kept above the notes panel for the preview's close button.
const PANEL_TOP: f32 = 72.0;

/// Magnification and place of a picture.
#[derive(Clone)]
pub(super) struct View {
    /// Magnification over the fitted size; 1 fits the picture to the window.
    zoom: f32,
    /// Offset of the picture's middle from the middle of its area.
    pan: (f32, f32),
    /// A change on its way.
    glide: Option<Glide>,
}

#[derive(Clone)]
struct Glide {
    from: (f32, (f32, f32)),
    to: (f32, (f32, f32)),
    /// Between the two, in hundredths.
    way: Spring,
}

impl Default for View {
    fn default() -> Self {
        Self { zoom: 1.0, pan: (0.0, 0.0), glide: None }
    }
}

impl View {
    fn magnified(&self) -> bool {
        self.zoom > 1.0
    }

    /// Where it will be at rest.
    fn target(&self) -> Self {
        let (zoom, pan) = self.glide.as_ref().map_or((self.zoom, self.pan), |glide| glide.to);
        Self { zoom, pan, glide: None }
    }

    fn glide_to(&mut self, to: Self) {
        let mut way = Spring::from_duration(0.0, ZOOM_GLIDE, 0.0);
        way.set_target(100.0);
        self.glide = Some(Glide { from: (self.zoom, self.pan), to: (to.zoom, to.pan), way });
    }

    /// Go back to the fitted size.
    pub(super) fn fit(&mut self) {
        if self.target().zoom != 1.0 || self.target().pan != (0.0, 0.0) {
            self.glide_to(Self::default());
        }
    }

    /// Move on by a frame; whether it still moves.
    pub(super) fn tick(&mut self) -> bool {
        let Some(glide) = self.glide.as_mut() else { return false };
        let moving = glide.way.tick() && !motion::reduced();
        let (from, to) = (glide.from, glide.to);
        if !moving {
            *self = Self { zoom: to.0, pan: to.1, glide: None };
            return false;
        }
        let t = glide.way.value() / 100.0;
        self.zoom = from.0 * (to.0 / from.0).powf(t);
        // Along with the size, so the point that is zoomed at stays in place.
        let t = if to.0 == from.0 { t } else { (self.zoom - from.0) / (to.0 - from.0) };
        let mix = |from: f32, to: f32| from + (to - from) * t;
        self.pan = (mix(from.1.0, to.1.0), mix(from.1.1, to.1.1));
        true
    }
}

/// The part of the window a picture is fitted to.
#[derive(Clone, Copy)]
pub(super) struct Room {
    pub(super) center: (f32, f32),
    pub(super) size: (f32, f32),
}

impl Room {
    /// The room in a `viewport` whose notes panel is open by `panel`, 0 to 1,
    /// above controls that take `below`.
    pub(super) fn new(viewport: (f32, f32), panel: f32, below: f32) -> Self {
        let right = panel * panel_width(viewport.0);
        let size = (
            (viewport.0 - 2.0 * MARGIN - right).max(1.0),
            (viewport.1 - MARGIN - below).max(1.0),
        );
        Self { center: (MARGIN + size.0 / 2.0, MARGIN + size.1 / 2.0), size }
    }

    /// `pan` kept where the picture still covers its room.
    fn hold(&self, pan: (f32, f32), size: (f32, f32)) -> (f32, f32) {
        let hold = |pan: f32, side: f32, room: f32| {
            let reach = if side > room { (side - room) / 2.0 + MARGIN } else { 0.0 };
            pan.clamp(-reach, reach)
        };
        (hold(pan.0, size.0, self.size.0), hold(pan.1, size.1, self.size.1))
    }

    /// Lay a picture of `natural` size out as `view` shows it.
    pub(super) fn frame(&self, natural: (f32, f32), view: &View, device: f32) -> Frame {
        let fit = (self.size.0 / natural.0).min(self.size.1 / natural.1).clamp(0.0, 1.0);
        let scale = fit * view.zoom;
        let (width, height) = (natural.0 * scale, natural.1 * scale);
        let pan = self.hold(view.pan, (width, height));
        let mut frame = Frame {
            room: *self,
            fit,
            scale,
            left: self.center.0 + pan.0 - width / 2.0,
            top: self.center.1 + pan.1 - height / 2.0,
            width,
            height,
        };
        // At rest the edges meet whole device pixels, which keeps text sharp.
        if view.glide.is_none() {
            let snap = |length: f32| (length * device).round() / device;
            (frame.left, frame.top) = (snap(frame.left), snap(frame.top));
            (frame.width, frame.height) =
                (snap(width).max(1.0 / device), snap(height).max(1.0 / device));
        }
        frame
    }
}

/// Where the picture is drawn this frame.
#[derive(Clone, Copy)]
pub(super) struct Frame {
    room: Room,
    /// Scale that fits the whole picture in its room.
    pub(super) fit: f32,
    /// Scale it is drawn at.
    pub(super) scale: f32,
    pub(super) left: f32,
    pub(super) top: f32,
    pub(super) width: f32,
    pub(super) height: f32,
}

impl Frame {
    pub(super) fn bounds(&self) -> Bounds<Pixels> {
        Bounds::new(gpui::point(px(self.left), px(self.top)), size(px(self.width), px(self.height)))
    }

    /// A point of the window as fractions of the picture.
    fn place(&self, (x, y): (f32, f32)) -> (f32, f32) {
        (
            ((x - self.left) / self.width).clamp(0.0, 1.0),
            ((y - self.top) / self.height).clamp(0.0, 1.0),
        )
    }

    fn contains(&self, (x, y): (f32, f32)) -> bool {
        x >= self.left
            && x <= self.left + self.width
            && y >= self.top
            && y <= self.top + self.height
    }

    fn max_zoom(&self) -> f32 {
        (MAX_SCALE.max(self.fit) / self.fit.max(f32::EPSILON)).max(1.0)
    }

    /// The view with `zoom`, where the point of the picture under `at` stays.
    fn zoomed(&self, zoom: f32, at: (f32, f32)) -> View {
        let zoom = zoom.clamp(1.0, self.max_zoom());
        if zoom <= 1.001 {
            return View::default();
        }
        let ratio = zoom * self.fit / self.scale.max(f32::EPSILON);
        let pan = |at: f32, start: f32, side: f32, middle: f32| {
            at - (at - start - side / 2.0) * ratio - middle
        };
        let pan = (
            pan(at.0, self.left, self.width, self.room.center.0),
            pan(at.1, self.top, self.height, self.room.center.1),
        );
        let side = ratio * self.width;
        View { zoom, pan: self.room.hold(pan, (side, ratio * self.height)), glide: None }
    }
}

/// What a press on the preview became.
enum Grip {
    /// Not more than a click yet.
    Click,
    Pan,
    Pen,
    Mark(usize),
}

struct Press {
    from: Point<Pixels>,
    pan: (f32, f32),
    /// The mark under the pointer.
    mark: Option<usize>,
    grip: Grip,
}

/// The eraser while it is in use (subscription-image-viewer.jsx:329–385).
struct Eraser {
    /// Brush width in hundredths of the fitted image's short edge.
    brush: u8,
    /// Where the pointer is over the preview.
    cursor: Option<Point<Pixels>>,
    drawing: bool,
}

impl Eraser {
    fn widen(&mut self, step: i8) {
        self.brush = self
            .brush
            .saturating_add_signed(step)
            .clamp(*BRUSH.start(), *BRUSH.end());
    }
}

/// An action of the menu.
#[derive(Clone, Copy, PartialEq)]
enum Action {
    Erase,
    CopyNotes,
    RemoveBackground,
    Resize(&'static str),
}

/// Fingers moving sideways over a fitted picture.
struct Swipe {
    way: f32,
    last: Instant,
    /// Whether this swipe has already stepped to another picture.
    spent: bool,
}

/// What the tools of the open preview are doing.
pub(super) struct Viewer {
    press: Option<Press>,
    swipe: Option<Swipe>,
    annotating: bool,
    /// The chosen color and width of the pen, by index.
    color: usize,
    width: usize,
    /// How many of all pictures are ready for the composer, while they are
    /// made ready.
    pub(super) adding: Option<(usize, usize)>,
    /// The picture that was chosen last.
    pub(super) anchor: Option<usize>,
    downloading: bool,
    eraser: Option<Eraser>,
    /// Whether the menu of further actions is open.
    menu: bool,
}

impl Default for Viewer {
    fn default() -> Self {
        Self {
            press: None,
            swipe: None,
            annotating: false,
            color: 0,
            width: 1,
            adding: None,
            anchor: None,
            downloading: false,
            eraser: None,
            menu: false,
        }
    }
}

/// Something that is shown above the picture and can be taken back there.
#[derive(Clone, Copy)]
enum Chip {
    Picked,
    Background,
    Ratio,
    Erased,
}

impl Lightbox {
    /// Whether every picture the menu applies to is asked for `action`.
    fn wished(&self, action: Action) -> bool {
        self.targets().iter().all(|index| {
            let wish = self.items[*index].wish;
            match action {
                Action::RemoveBackground => wish.background,
                Action::Resize(ratio) => wish.ratio == Some(ratio),
                Action::Erase | Action::CopyNotes => false,
            }
        })
    }
}

impl Viewer {
    /// Whether another picture can be shown now.
    pub(super) fn can_step(&self) -> bool {
        self.adding.is_none()
    }

    /// The tool whose steps undo takes back.
    fn tool(&self) -> Tool {
        if self.eraser.is_some() {
            Tool::Eraser
        } else if self.annotating {
            Tool::Pen
        } else {
            Tool::Any
        }
    }

    /// Another picture is shown.
    pub(super) fn stepped(&mut self) {
        self.press = None;
        self.menu = false;
        if let Some(eraser) = self.eraser.as_mut() {
            eraser.drawing = false;
        }
    }
}

fn point(position: Point<Pixels>) -> (f32, f32) {
    (f32::from(position.x), f32::from(position.y))
}

/// Factor of the zoom for a scroll of `delta`.
fn scroll_factor(delta: ScrollDelta) -> f32 {
    let pixels = match delta {
        ScrollDelta::Pixels(delta) => f32::from(delta.y),
        ScrollDelta::Lines(delta) => delta.y * 40.0,
    };
    1.0025_f32.powf(pixels.clamp(-160.0, 160.0))
}

impl Hero {
    fn viewer_frame(&self, view: &View, window: &Window) -> Option<Frame> {
        let open = self.lightbox.as_ref()?;
        Some(open.room(window).frame(open.item().natural(), view, window.scale_factor()))
    }

    fn shown_frame(&self, window: &Window) -> Option<Frame> {
        self.viewer_frame(&self.lightbox.as_ref()?.item().view, window)
    }

    /// Change the zoom by `factor` around `at` or the middle, at once or on a
    /// spring.
    fn viewer_zoom(
        &mut self,
        factor: f32,
        at: Option<(f32, f32)>,
        glides: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let Some(view) = self.lightbox.as_ref().map(|open| open.item().view.target()) else { return };
        let Some(frame) = self.viewer_frame(&view, window) else { return };
        let next = frame.zoomed(view.zoom * factor, at.unwrap_or(frame.room.center));
        if let Some(open) = self.lightbox.as_mut() {
            let view = &mut open.item_mut().view;
            if glides { view.glide_to(next) } else { *view = next }
        }
        cx.notify();
    }

    fn viewer_fit(&mut self, cx: &mut Context<Self>) {
        if let Some(open) = self.lightbox.as_mut() {
            open.item_mut().view.fit();
        }
        cx.notify();
    }

    fn viewer_pinch(&mut self, event: &PinchEvent, window: &mut Window, cx: &mut Context<Self>) {
        let factor = (1.0 + event.delta).max(0.1);
        self.viewer_zoom(factor, Some(point(event.position)), false, window, cx);
        cx.stop_propagation();
    }

    /// A mouse wheel zooms. Fingers on a trackpad move a magnified picture, and
    /// step through the pictures at the fitted size.
    fn viewer_scroll(
        &mut self,
        event: &ScrollWheelEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        if event.wheel || event.modifiers.platform || event.modifiers.control {
            let factor = scroll_factor(event.delta);
            self.viewer_zoom(factor, Some(point(event.position)), event.wheel, window, cx);
            return;
        }
        let Some(frame) = self.shown_frame(window) else { return };
        let Some(open) = self.lightbox.as_mut() else { return };
        let (x, y) = point(event.delta.pixel_delta(px(16.0)));
        let view = &mut open.item_mut().view;
        if view.magnified() {
            view.glide = None;
            let pan = (view.pan.0 + x, view.pan.1 + y);
            view.pan = frame.room.hold(pan, (frame.width, frame.height));
            open.viewer.swipe = None;
            cx.notify();
            return;
        }
        let now = Instant::now();
        let rested = open.viewer.swipe.as_ref().is_none_or(|swipe| now - swipe.last > SWIPE_REST);
        if rested {
            open.viewer.swipe = Some(Swipe { way: 0.0, last: now, spent: false });
        }
        let Some(swipe) = open.viewer.swipe.as_mut() else { return };
        swipe.last = now;
        if x.abs() > y.abs() {
            swipe.way += x;
        }
        if !swipe.spent && swipe.way.abs() >= SWIPE {
            swipe.spent = true;
            let step = if swipe.way > 0.0 { -1 } else { 1 };
            self.step_gallery(step, window, cx);
        }
    }

    fn viewer_press(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(frame) = self.shown_frame(window) else { return };
        let Some(open) = self.lightbox.as_mut() else { return };
        let at = point(event.position);
        // The press that dismisses the menu does nothing else.
        if open.viewer.adding.is_some() || super::press::closed_at(VIEWER_MENU, event.position) {
            return;
        }
        let editable = open.item().editable();
        if let Some(eraser) = open.viewer.eraser.as_mut() {
            if frame.contains(at) && editable {
                eraser.drawing = true;
                // The brush keeps its width on screen at any zoom.
                let size = f32::from(eraser.brush) / 100.0 * frame.fit / frame.scale;
                open.item_mut().ink.erase(size, frame.place(at));
                cx.notify();
            }
            return;
        }
        // A press ends the writing of a note.
        window.focus(open.focus());
        let item = open.item_mut();
        let mark = item.ink.under(frame.place(at), (frame.width, frame.height));
        let view = item.view.target();
        item.view = view.clone();
        let mark = mark.filter(|_| frame.contains(at));
        open.viewer.press =
            Some(Press { from: event.position, pan: view.pan, mark, grip: Grip::Click });
        cx.notify();
    }

    fn viewer_move(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(frame) = self.shown_frame(window) else { return };
        let Some(open) = self.lightbox.as_mut() else { return };
        let at = point(event.position);
        if let Some(eraser) = open.viewer.eraser.as_mut() {
            eraser.cursor = frame.contains(at).then_some(event.position);
            eraser.drawing &= event.pressed_button == Some(MouseButton::Left);
            if eraser.drawing {
                open.item_mut().ink.erase_to(frame.place(at));
            }
            cx.notify();
            return;
        }
        let annotating = open.viewer.annotating && open.item().editable();
        let (color, width) = (open.viewer.color, open.viewer.width);
        let Some(mut press) = open.viewer.press.take() else { return };
        if event.pressed_button != Some(MouseButton::Left) {
            return;
        }
        let from = point(press.from);
        let way = (at.0 - from.0, at.1 - from.1);
        let item = open.item_mut();
        if matches!(press.grip, Grip::Click) && way.0.hypot(way.1) > DRAG_SLOP {
            press.grip = match press.mark {
                Some(mark) if annotating => Grip::Mark(mark),
                _ if annotating && frame.contains(from) => {
                    item.ink.begin(COLORS[color], WIDTHS[width], frame.place(from));
                    Grip::Pen
                }
                _ => Grip::Pan,
            };
        }
        let size = (frame.width, frame.height);
        match press.grip {
            Grip::Click => {}
            Grip::Pan if item.view.magnified() => {
                let pan = (press.pan.0 + way.0, press.pan.1 + way.1);
                item.view.pan = frame.room.hold(pan, size);
            }
            Grip::Pan => {}
            Grip::Pen => item.ink.draw(frame.place(at), size),
            Grip::Mark(index) => {
                if let Some(mark) = item.ink.marks.get_mut(index) {
                    mark.at = frame.place(at);
                }
            }
        }
        open.viewer.press = Some(press);
        cx.notify();
    }

    fn viewer_release(
        &mut self,
        event: &MouseUpEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(frame) = self.shown_frame(window) else { return };
        let Some(open) = self.lightbox.as_mut() else { return };
        if let Some(eraser) = open.viewer.eraser.as_mut() {
            eraser.drawing = false;
            return;
        }
        let Some(press) = open.viewer.press.take() else { return };
        cx.notify();
        if !matches!(press.grip, Grip::Click) {
            return;
        }
        let at = point(event.position);
        let annotating = open.viewer.annotating;
        let editable = open.item().editable();
        if let Some(mark) = press.mark {
            let note = open.item().ink.marks.get(mark).map(|mark| mark.note.clone());
            if let Some(note) = note {
                window.focus(&note.read(cx).focus_handle(cx));
            }
        } else if annotating && editable && frame.contains(at) {
            let note = open.item_mut().ink.mark(frame.place(at), "", cx);
            window.focus(&note.read(cx).focus_handle(cx));
        } else if !annotating && !frame.contains(at) {
            self.close_lightbox(window, cx);
        }
    }

    /// Leave the menu, the eraser, the pen or the choice of pictures; `false`
    /// when none is in use.
    pub(super) fn viewer_step_back(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(open) = self.lightbox.as_mut() else {
            return false;
        };
        let viewer = &mut open.viewer;
        let left = std::mem::take(&mut viewer.menu)
            || viewer.eraser.take().is_some()
            || std::mem::take(&mut viewer.annotating);
        let chosen = !left && open.picked() > 0;
        if chosen {
            self.pick_all(false, cx);
        }
        cx.notify();
        left || chosen
    }

    fn viewer_undo(&mut self, cx: &mut Context<Self>) {
        if let Some(open) = self.lightbox.as_mut().filter(|open| open.viewer.adding.is_none()) {
            let tool = open.viewer.tool();
            open.item_mut().ink.undo(tool);
        }
        cx.notify();
    }

    /// Zoom, undo and the eraser's brush width, from the keyboard.
    pub(super) fn viewer_key(
        &mut self,
        key: &gpui::Keystroke,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let Some(open) = self.lightbox.as_mut() else {
            return;
        };
        let eraser = open.viewer.eraser.as_mut();
        match (key.key.as_str(), eraser) {
            ("z", _) if key.modifiers.platform || key.modifiers.control => self.viewer_undo(cx),
            ("[", Some(eraser)) => eraser.widen(-1),
            ("]", Some(eraser)) => eraser.widen(1),
            ("+" | "=", _) => self.viewer_zoom(ZOOM_STEP, None, true, window, cx),
            ("-", _) => self.viewer_zoom(1.0 / ZOOM_STEP, None, true, window, cx),
            ("f" | "0", _) => self.viewer_fit(cx),
            _ => {}
        }
        cx.notify();
    }

    /// Whether a mark's note has the keyboard.
    pub(super) fn viewer_note_focused(&self, window: &Window, cx: &App) -> bool {
        self.lightbox.as_ref().is_some_and(|open| {
            let marks = &open.item().ink.marks;
            marks.iter().any(|mark| mark.note.read(cx).focus_handle(cx).is_focused(window))
        })
    }

    fn remove_mark(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(open) = self.lightbox.as_mut() {
            open.item_mut().ink.remove(index);
        }
        cx.notify();
    }

    fn toggle_annotating(&mut self, cx: &mut Context<Self>) {
        if let Some(open) = self.lightbox.as_mut() {
            open.viewer.annotating = !open.viewer.annotating;
            open.viewer.menu = false;
        }
        cx.notify();
    }

    /// Carry out an action of the menu. The background and the shape belong to
    /// every chosen picture, and go back when all of them have it already.
    fn viewer_choose(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = self.lightbox.as_mut().filter(|open| open.viewer.adding.is_none()) else {
            return;
        };
        open.viewer.menu = false;
        cx.notify();
        let wish: fn(&mut Wish, &'static str, bool) = match action {
            Action::Erase => {
                open.viewer.annotating = false;
                open.viewer.eraser = Some(Eraser { brush: 5, cursor: None, drawing: false });
                return;
            }
            Action::CopyNotes => return self.copy_notes(window, cx),
            Action::RemoveBackground => |wish, _, on| wish.background = on,
            Action::Resize(_) => |wish, ratio, on| wish.ratio = on.then_some(ratio),
        };
        let ratio = if let Action::Resize(ratio) = action { ratio } else { "" };
        let on = !open.wished(action);
        for index in open.targets() {
            wish(&mut open.items[index].wish, ratio, on);
        }
        // A picture alone has nothing to wait for.
        if open.items.len() == 1 {
            self.add_to_composer(window, cx);
        }
    }

    /// Take something back that was asked for the picture in the middle.
    fn viewer_unwish(&mut self, chip: Chip, cx: &mut Context<Self>) {
        let Some(open) = self.lightbox.as_mut().filter(|open| open.viewer.adding.is_none()) else {
            return;
        };
        let item = open.item_mut();
        match chip {
            Chip::Picked => return self.pick_all(false, cx),
            Chip::Background => item.wish.background = false,
            Chip::Ratio => item.wish.ratio = None,
            Chip::Erased => item.ink.keep_all(),
        }
        cx.notify();
    }

    /// Copy the notes as numbered lists: those of the chosen pictures, or of
    /// the one in the middle.
    fn copy_notes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = self.lightbox.as_ref() else { return };
        let notes: Vec<_> = open
            .targets()
            .into_iter()
            .map(|index| (index + 1, numbered(&open.items[index].ink.notes(cx))))
            .filter(|(_, notes)| !notes.is_empty())
            .collect();
        if notes.is_empty() {
            return;
        }
        let text = image_edits::notes_text(&notes, cx);
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
        self.show_composer_toast(t(cx, "imageCopied").into(), window, cx);
    }

    fn download_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = self.lightbox.as_mut().filter(|open| !open.viewer.downloading) else {
            return;
        };
        let Some(loaded) = open.item().loaded.clone() else { return };
        let drawn = open.item().ink.drawn();
        open.viewer.downloading = true;
        cx.notify();
        let svg = cx.svg_renderer();
        cx.spawn_in(window, async move |hero, cx| {
            let file = async {
                let (mut bytes, mut media) = source(&loaded).await.ok()?;
                let mut name = match &loaded.about.original {
                    Some((_, original)) => original["name"].as_str().map(image_tools::file_name)?,
                    None => with_ending(&loaded.about.name, &media),
                };
                if !drawn.is_empty() {
                    let kind = media.clone();
                    let (inked, kind) = cx
                        .background_executor()
                        .spawn(async move {
                            image_ink::finished(&bytes, &kind, &drawn, photo::EDGE as u32, &svg)
                        })
                        .await?;
                    name = renamed(&name, kind);
                    (bytes, media) = (inked, kind.to_owned());
                }
                crate::platform::blob_from_bytes(&bytes, &media).zip(Some(name))
            }
            .await;
            let saved = match file {
                Some((blob, name)) => crate::platform::save_blob(&name, &blob),
                None => Err("the picture could not be read".into()),
            };
            let _ = hero.update_in(cx, |hero, window, cx| {
                if let Some(open) = hero.lightbox.as_mut() {
                    open.viewer.downloading = false;
                }
                // The window shows the file in the Finder.
                if cfg!(target_arch = "wasm32") && saved.is_ok() {
                    let text = cx.t("fileActions", "menu.downloadStarted");
                    hero.show_success_toast(text, window, cx);
                }
                if let Err(error) = saved {
                    log::warn!("image download: {error}");
                    let text = cx.t(NS, "native.imageViewer.downloadFailed").into();
                    hero.show_composer_toast(text, window, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Put every picture with edits in the composer. Those of the draft take the
    /// place of their earlier versions.
    fn add_to_composer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = self.lightbox.as_ref().filter(|open| open.viewer.adding.is_none()) else {
            return;
        };
        let (tasks, session) = (open.tasks(cx), open.session.clone());
        if tasks.is_empty() {
            self.close_lightbox(window, cx);
        } else {
            self.hand_over(tasks, session, window, cx);
        }
    }

    /// The eraser's brush under the pointer.
    pub(super) fn viewer_brush(&self, frame: &Frame) -> Option<AnyElement> {
        let eraser = self.lightbox.as_ref()?.viewer.eraser.as_ref()?;
        let cursor = eraser.cursor?;
        let short = frame.width.min(frame.height);
        let brush = f32::from(eraser.brush) / 100.0 * short * frame.fit / frame.scale;
        Some(
            div()
                .absolute()
                .left(cursor.x - px(brush / 2.0))
                .top(cursor.y - px(brush / 2.0))
                .size(px(brush))
                .rounded_full()
                .border_1()
                .border_color(gpui::white())
                .into_any_element(),
        )
    }

    /// The layer that takes the pointer over the whole preview.
    pub(super) fn viewer_stage(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let cursor = self.lightbox.as_ref().map(|open| {
            let viewer = &open.viewer;
            let panning =
                viewer.press.as_ref().is_some_and(|press| matches!(press.grip, Grip::Pan));
            if panning {
                CursorStyle::ClosedHand
            } else if viewer.annotating || viewer.eraser.is_some() {
                CursorStyle::Crosshair
            } else if open.item().view.magnified() {
                CursorStyle::OpenHand
            } else {
                CursorStyle::Arrow
            }
        });
        div()
            .id("image-viewer-stage")
            .absolute()
            .inset_0()
            .cursor(cursor.unwrap_or(CursorStyle::Arrow))
            .on_pinch(cx.listener(Self::viewer_pinch))
            .on_scroll_wheel(cx.listener(Self::viewer_scroll))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::viewer_press))
            .on_mouse_move(cx.listener(Self::viewer_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::viewer_release))
    }

    /// The toolbar at the bottom: zoom, pen or eraser, and what to do with the
    /// picture.
    pub(super) fn viewer_bar(
        &self,
        frame: &Frame,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let open = self.lightbox.as_ref()?;
        let choices = &self.turn.codex_picker.choices;
        if choices.image_viewer == Some(false) {
            return None;
        }
        // On a narrow window the buttons show their icons only.
        let narrow = f32::from(window.viewport_size().width) < 620.0;
        let tools = if open.viewer.eraser.is_some() {
            self.eraser_bar(narrow, cx)
        } else if open.viewer.annotating {
            self.pen_bar(narrow, cx)
        } else {
            self.picture_bar(frame, narrow, cx)
        };
        let hint = if open.viewer.eraser.is_some() {
            Some(SharedString::from(t(cx, "imageEraseHint")))
        } else {
            open.viewer.annotating.then(|| cx.t(NS, "native.imageViewer.annotateHint"))
        };
        let hint = hint.filter(|_| open.item().editable()).map(|hint| {
            div()
                .px(px(10.0))
                .py(px(3.0))
                .rounded_full()
                .bg(gpui::black().opacity(0.55))
                .text_xs()
                .text_color(gpui::white())
                .child(hint)
        });
        let chips = self.chips(cx);
        let theme = cx.theme();
        let p = theme.palette;
        let bar = div()
            .id("image-viewer-bar")
            .occlude()
            .relative()
            .flex()
            .items_center()
            .gap(px(2.0))
            .p(px(5.0))
            .rounded(px(radius::LG + 5.0))
            .border(hairline())
            .border_color(p.alias_border_l2_darkmode_thin)
            .bg(p.specific_input_major)
            .shadow(theme.elevation_prominent(p.alias_border_l4))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_up(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .children(tools);
        Some(
            // In the middle of the room the picture has.
            div()
                .absolute()
                .left_0()
                .w(px(2.0 * frame.room.center.0))
                .top_0()
                .bottom_0()
                .flex()
                .flex_col()
                .items_center()
                .justify_between()
                .pt(px(10.0))
                .pb(px(BAR_BOTTOM))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .justify_center()
                        .gap(px(6.0))
                        // Clear of the close button.
                        .px(px(64.0))
                        .children(hint)
                        .children(chips),
                )
                .child(bar)
                .into_any_element(),
        )
    }

    /// Zoom, the pen, and what to do with the picture.
    fn picture_bar(&self, frame: &Frame, narrow: bool, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(open) = self.lightbox.as_ref() else { return Vec::new() };
        let p = cx.theme().palette;
        let (viewer, item) = (&open.viewer, open.item());
        let choices = &self.turn.codex_picker.choices;
        let annotates = choices.image_annotations != Some(false) && item.editable();
        // Without the subscription nothing is set up to carry these out.
        let edits = choices.image_editing == Some(true) && (item.editable() || open.picked() > 0);
        let zoom = item.view.target().zoom;
        let percent = SharedString::from(format!("{}%", (frame.scale * 100.0).round()));
        let mut tools = vec![
            tool("image-viewer-zoom-out", None, "−".into(), zoom > 1.0, false, cx)
                .on_click(cx.listener(|hero, _, window, cx| {
                    hero.viewer_zoom(1.0 / ZOOM_STEP, None, true, window, cx)
                }))
                .into_any_element(),
            div()
                .w(px(46.0))
                .flex()
                .justify_center()
                .text_sm()
                .text_color(p.alias_label_secondary)
                .child(percent)
                .into_any_element(),
            tool("image-viewer-zoom-in", None, "+".into(), zoom < frame.max_zoom(), false, cx)
                .on_click(cx.listener(|hero, _, window, cx| {
                    hero.viewer_zoom(ZOOM_STEP, None, true, window, cx)
                }))
                .into_any_element(),
        ];
        let fit: SharedString = cx.t(NS, "native.imageViewer.fit").into();
        tools.push(
            named("image-viewer-fit", "fullscreen-outline", fit, zoom > 1.0, false, narrow, cx)
                .on_click(cx.listener(|hero, _, _, cx| hero.viewer_fit(cx)))
                .into_any_element(),
        );
        tools.push(divider(cx));
        if annotates {
            let label = cx.t(NS, "native.imageViewer.annotate").into();
            tools.push(
                named("image-viewer-annotate", "edit-outline", label, true, false, narrow, cx)
                    .on_click(cx.listener(|hero, _, _, cx| hero.toggle_annotating(cx)))
                    .into_any_element(),
            );
        }
        let download = if viewer.downloading {
            t(cx, "imageDownloadPreparing").into()
        } else {
            cx.t(NS, "native.imageViewer.download").into()
        };
        let ready = !viewer.downloading;
        tools.push(
            named("image-viewer-download", "download-outline", download, ready, false, true, cx)
                .on_click(cx.listener(|hero, _, window, cx| hero.download_preview(window, cx)))
                .into_any_element(),
        );
        if let Some(add) = self.add_button(narrow, cx) {
            tools.extend([divider(cx), add]);
        }
        if edits {
            tools.push(self.viewer_more(cx));
        }
        tools
    }

    /// Hands the pictures over to the composer, `None` when it has them all.
    fn add_button(&self, narrow: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        let p = cx.theme().palette;
        let open = self.lightbox.as_ref()?;
        let handed = open.handed(cx);
        if handed.is_empty() {
            return None;
        }
        let adding = open.viewer.adding;
        let count = handed.len().to_string();
        let label: SharedString = match adding {
            Some((done, total)) if total > 1 => cx
                .t_with(
                    NS,
                    "native.imageViewer.preparing",
                    &[("done", &done.max(1).to_string()), ("total", &total.to_string())],
                )
                .into(),
            Some(_) => t(cx, "imageEditPreparing").into(),
            None if handed == [open.at] => cx.t(NS, "native.imageViewer.addToComposer").into(),
            None => cx.t_with(NS, "native.imageViewer.addSeveral", &[("count", &count)]).into(),
        };
        let adding = adding.is_some();
        Some(
        div()
            .id("image-viewer-add")
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.0))
            .h(px(30.0))
            .px(px(12.0))
            .rounded(px(radius::LG))
            .bg(p.alias_brand_primary)
            .text_sm()
            .font_weight(FontWeight::MEDIUM)
            .text_color(p.specific_input_major)
            .whitespace_nowrap()
            .map(|button| {
                if adding { button.opacity(0.6) } else { button.cursor_pointer().hover(|button| button.opacity(0.88)) }
            })
            .child(icon("plus-outline").size(15.0).color(p.specific_input_major))
            .map(|button| {
                if narrow {
                    button
                        .when(handed.len() > 1, |button| button.child(SharedString::from(count)))
                        .child(hint("image-viewer-add-hint", label, Side::Top))
                } else {
                    button.child(label)
                }
            })
            .on_click(cx.listener(|hero, _, window, cx| hero.add_to_composer(window, cx)))
            .into_any_element(),
        )
    }

    /// Colors and widths of the pen.
    fn pen_bar(&self, narrow: bool, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(open) = self.lightbox.as_ref() else { return Vec::new() };
        let p = cx.theme().palette;
        let viewer = &open.viewer;
        let seat = |id: (&'static str, usize), chosen: bool| {
            div()
                .id(id)
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(28.0))
                .rounded(px(radius::LG))
                .cursor_pointer()
                .when(chosen, |seat| seat.bg(p.alias_button_tool_bar_hover))
                .hover(|seat| seat.bg(p.alias_button_tool_bar_hover))
        };
        let mut tools = Vec::new();
        for (index, color) in COLORS.into_iter().enumerate() {
            let chosen = viewer.color == index;
            tools.push(
                seat(("image-viewer-color", index), chosen)
                    .child(
                        div()
                            .size(px(if chosen { 18.0 } else { 14.0 }))
                            .rounded_full()
                            .border(hairline())
                            .border_color(p.alias_border_l2)
                            .bg(gpui::rgb(color)),
                    )
                    .on_click(cx.listener(move |hero, _, _, cx| {
                        if let Some(open) = hero.lightbox.as_mut() {
                            open.viewer.color = index;
                        }
                        cx.notify();
                    }))
                    .into_any_element(),
            );
        }
        tools.push(divider(cx));
        for (index, dot) in [4.0, 8.0, 13.0].into_iter().enumerate() {
            tools.push(
                seat(("image-viewer-width", index), viewer.width == index)
                    .child(div().size(px(dot)).rounded_full().bg(p.alias_label_primary))
                    .on_click(cx.listener(move |hero, _, _, cx| {
                        if let Some(open) = hero.lightbox.as_mut() {
                            open.viewer.width = index;
                        }
                        cx.notify();
                    }))
                    .into_any_element(),
            );
        }
        tools.push(divider(cx));
        let drawn = !open.item().ink.is_empty(Tool::Pen);
        tools.push(
            tool("image-viewer-undo", None, t(cx, "imageUndo").into(), drawn, false, cx)
                .on_click(cx.listener(|hero, _, _, cx| hero.viewer_undo(cx)))
                .into_any_element(),
        );
        let done = cx.t(NS, "native.imageViewer.annotateDone").into();
        tools.push(
            named("image-viewer-annotate", "check-outline", done, true, false, narrow, cx)
                .on_click(cx.listener(|hero, _, _, cx| hero.toggle_annotating(cx)))
                .into_any_element(),
        );
        tools.extend(self.add_button(narrow, cx));
        tools
    }

    /// The eraser's brush, and what to do with the erased area.
    fn eraser_bar(&self, narrow: bool, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(open) = self.lightbox.as_ref() else { return Vec::new() };
        let Some(eraser) = open.viewer.eraser.as_ref() else { return Vec::new() };
        let p = cx.theme().palette;
        let erased = !open.item().ink.is_empty(Tool::Eraser);
        let widen = |step: i8| {
            cx.listener(move |hero: &mut Hero, _: &gpui::ClickEvent, _: &mut Window, cx| {
                let open = hero.lightbox.as_mut();
                if let Some(eraser) = open.and_then(|open| open.viewer.eraser.as_mut()) {
                    eraser.widen(step);
                    cx.notify();
                }
            })
        };
        let (thinner, thicker) = (widen(-1), widen(1));
        let label = |text: &'static str| {
            div()
                .px(px(6.0))
                .text_sm()
                .whitespace_nowrap()
                .text_color(p.alias_label_secondary)
                .child(text)
                .into_any_element()
        };
        let mut tools = Vec::new();
        if !narrow {
            tools.push(label(t(cx, "imageBrushSize")));
        }
        tools.extend([
            tool("image-viewer-thinner", None, "−".into(), eraser.brush > *BRUSH.start(), false, cx)
                .on_click(thinner)
                .into_any_element(),
            div()
                .w(px(34.0))
                .flex()
                .justify_center()
                .text_sm()
                .text_color(p.alias_label_secondary)
                .child(format!("{}%", eraser.brush))
                .into_any_element(),
            tool("image-viewer-thicker", None, "+".into(), eraser.brush < *BRUSH.end(), false, cx)
                .on_click(thicker)
                .into_any_element(),
            divider(cx),
            tool("image-viewer-undo", None, t(cx, "imageUndo").into(), erased, false, cx)
                .on_click(cx.listener(|hero, _, _, cx| hero.viewer_undo(cx)))
                .into_any_element(),
            named("image-viewer-erase-done", "check-outline", cx.t(NS, "native.imageViewer.eraseDone").into(), true, false, narrow, cx)
                .on_click(cx.listener(|hero, _, _, cx| {
                    hero.viewer_step_back(cx);
                }))
                .into_any_element(),
        ]);
        tools.extend(self.add_button(narrow, cx));
        tools
    }

    /// Further actions on the image, in a menu above their button
    /// (image-official-tools.js:20–37).
    fn viewer_more(&self, cx: &mut Context<Self>) -> AnyElement {
        let shown = self.lightbox.as_ref().filter(|open| open.viewer.menu);
        let open = shown.is_some();
        let list = shown.map(|shown| {
            div()
                .absolute()
                .right_0()
                .bottom(px(40.0))
                .child(motion::menu(VIEWER_MENU, self.viewer_menu(shown, cx)))
        });
        div()
            .relative()
            .child(
                tool("image-viewer-more", Some("ellipsis-outline"), "".into(), true, open, cx)
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(|hero, event, _, cx| {
                        if super::press::closed_by(VIEWER_MENU, event) {
                            return;
                        }
                        if let Some(open) = hero.lightbox.as_mut() {
                            open.viewer.menu = !open.viewer.menu;
                            cx.notify();
                        }
                    }))
                    .when(!open, |more| {
                        more.child(hint("image-viewer-more-hint", t(cx, "imageMore"), Side::Top))
                    }),
            )
            .children(list)
            .into_any_element()
    }

    fn viewer_menu(&self, open: &Lightbox, cx: &mut Context<Self>) -> Stateful<Div> {
        let p = cx.theme().palette;
        let owner = cx.weak_entity();
        let choose = |action: Action| {
            let owner = owner.clone();
            move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
                let _ = owner.update(cx, |hero, cx| hero.viewer_choose(action, window, cx));
            }
        };
        let row = |id: &'static str, glyph: &'static str, label: &'static str, cx: &App| {
            menu::row(id, glyph, label.into(), Vec::new(), Some(menu::Tone::Normal), cx)
        };
        // Each shape is drawn at its ratio above its name.
        let shapes = image_tools::RATIOS.map(|(name, ratio)| {
            let (width, height) = image_tools::sides(ratio).unwrap_or((1.0, 1.0));
            let scale = 18.0 / width.max(height);
            let label = format!("{} {ratio}", t(cx, name));
            div()
                .id(name)
                .relative()
                .flex()
                .flex_col()
                .flex_1()
                .items_center()
                .gap(px(4.0))
                .py(px(6.0))
                .rounded(px(radius::MD))
                .cursor_pointer()
                .hover(|shape| shape.bg(p.alias_interactive_bg_hover))
                .child(
                    div().size(px(20.0)).flex().items_center().justify_center().child(
                        div()
                            .w(px(width * scale))
                            .h(px(height * scale))
                            .rounded(px(3.0))
                            .border(px(1.5))
                            .border_color(p.alias_menu_icon),
                    ),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .line_height(px(14.0))
                        .text_color(p.alias_label_secondary)
                        .child(ratio),
                )
                .child(hint(name, label, Side::Top))
                .when(open.wished(Action::Resize(ratio)), |shape| {
                    shape.bg(p.alias_button_tool_bar_hover)
                })
                .on_click(choose(Action::Resize(ratio)))
        });
        let marked = open.targets().iter().any(|index| !open.items[*index].ink.marks.is_empty());
        let editable = open.item().editable();
        let list = menu::surface(cx)
            .id(VIEWER_MENU)
            .w(px(264.0))
            .on_mouse_down_out(cx.listener(|hero, event: &MouseDownEvent, _, cx| {
                super::press::dismissed(VIEWER_MENU, event.position);
                if let Some(open) = hero.lightbox.as_mut() {
                    open.viewer.menu = false;
                    cx.notify();
                }
            }))
            .when(editable, |list| {
                list.child(
                    row("image-viewer-erase", "trash-outline", t(cx, "imageErase"), cx)
                        .on_click(choose(Action::Erase)),
                )
            });
        let list = list.when(self.sketches() && editable, |list| {
            list.child(
                row("image-viewer-sketch", "edit-outline", t(cx, "imageToSketch"), cx)
                    .on_click(cx.listener(|hero, _, window, cx| hero.sketch_preview(window, cx))),
            )
        });
        let background = open.wished(Action::RemoveBackground);
        list.when(marked, |list| {
            list.child(
                row("image-viewer-copy-notes", "copy-outline", t(cx, "imageCopyNotes"), cx)
                    .on_click(choose(Action::CopyNotes)),
            )
        })
        .when(editable || marked, |list| list.child(menu::separator(cx)))
        .children(self.viewer_scope(open, cx))
        .child(
            menu::choice(
                "image-viewer-background",
                "sparkle",
                t(cx, "imageRemoveBackground").into(),
                background,
                cx,
            )
            .on_click(choose(Action::RemoveBackground)),
        )
        .child(menu::label(t(cx, "imageResize").into(), cx))
        .child(div().flex().flex_none().gap(px(2.0)).children(shapes))
    }

    /// Which pictures the actions below it apply to, `None` with a single one.
    fn viewer_scope(&self, open: &Lightbox, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !open.picks() {
            return None;
        }
        let p = cx.theme().palette;
        let picked = open.picked();
        let all = open.items.iter().filter(|item| item.editable()).count();
        let counted = |key, count: usize| -> SharedString {
            cx.t_with(NS, key, &[("count", &count.to_string())]).into()
        };
        // What it is called, whether it is in force, and what it chooses.
        let mut scopes = vec![
            (cx.t(NS, "native.imageViewer.thisImage").into(), picked == 0, Some(false)),
            (counted("native.imageViewer.allImages", all), picked == all, Some(true)),
        ];
        if picked > 0 && picked < all {
            scopes.insert(1, (counted("native.imageViewer.selected", picked), true, None));
        }
        let scopes = scopes.into_iter().enumerate().map(|(index, (name, chosen, all))| {
            div()
                .id(("image-viewer-scope", index))
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .h(px(24.0))
                .px(px(6.0))
                .rounded(px(radius::MD))
                .text_size(px(12.0))
                .whitespace_nowrap()
                .text_color(if chosen { p.alias_label_primary } else { p.alias_label_secondary })
                .when(chosen, |scope| scope.bg(p.specific_input_major))
                .when_some(all.filter(|_| !chosen), |scope, all| {
                    scope
                        .cursor_pointer()
                        .hover(|scope| scope.text_color(p.alias_label_primary))
                        .on_click(cx.listener(move |hero, _, _, cx| hero.pick_all(all, cx)))
                })
                .child(name)
        });
        let track = div()
            .flex()
            .flex_none()
            .mx(px(4.0))
            .mb(px(4.0))
            .p(px(2.0))
            .gap(px(2.0))
            .rounded(px(radius::MD + 2.0))
            .bg(p.alias_interactive_bg_hover)
            .children(scopes);
        let name = menu::label(cx.t(NS, "native.imageViewer.applyTo").into(), cx);
        Some(div().flex().flex_col().child(name).child(track).into_any_element())
    }

    /// What is chosen and what the picture in the middle is asked for, each
    /// with a button that takes it back.
    fn chips(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(open) = self.lightbox.as_ref() else { return Vec::new() };
        let item = open.item();
        let mut chips: Vec<(Chip, SharedString)> = Vec::new();
        if open.picked() > 0 {
            let count = open.picked().to_string();
            let name = cx.t_with(NS, "native.imageViewer.selected", &[("count", &count)]);
            chips.push((Chip::Picked, name.into()));
        }
        if item.wish.background {
            chips.push((Chip::Background, t(cx, "imageRemoveBackground").into()));
        }
        if let Some(ratio) = item.wish.ratio {
            chips.push((Chip::Ratio, format!("{} {ratio}", t(cx, "imageResize")).into()));
        }
        if !item.ink.erased.is_empty() {
            chips.push((Chip::Erased, t(cx, "imageErase").into()));
        }
        chips
            .into_iter()
            .map(|(chip, name)| {
                div()
                    .id(("image-viewer-chip", chip as usize))
                    .occlude()
                    .flex()
                    .items_center()
                    .gap(px(5.0))
                    .pl(px(10.0))
                    .pr(px(6.0))
                    .py(px(3.0))
                    .rounded_full()
                    .bg(gpui::black().opacity(0.55))
                    .text_xs()
                    .whitespace_nowrap()
                    .text_color(gpui::white())
                    .cursor_pointer()
                    .hover(|chip| chip.bg(gpui::black().opacity(0.75)))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_mouse_up(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |hero, _, _, cx| hero.viewer_unwish(chip, cx)))
                    .child(name)
                    .child(icon("close-outline").size(11.0).color(gpui::white().opacity(0.8)))
                    .into_any_element()
            })
            .collect()
    }

    /// Puts the image on the chat's sketch board.
    fn sketch_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let loaded = self.lightbox.as_ref().and_then(|open| open.item().loaded.clone());
        let file = loaded.and_then(|loaded| crate::platform::blob_file(&loaded.blob, &loaded.about.name));
        self.close_lightbox(window, cx);
        self.open_sketch(file, window, cx);
    }

    /// The notes at the right while marks exist. `open` is how far it has come
    /// in, 0 to 1.
    pub(super) fn viewer_panel(
        &self,
        open: f32,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let marks = &self.lightbox.as_ref()?.item().ink.marks;
        if marks.is_empty() {
            return None;
        }
        let theme = cx.theme();
        let p = theme.palette;
        let shadow = theme.elevation_prominent(p.alias_border_l4);
        let viewport = window.viewport_size();
        let width = panel_width(viewport.width.into());
        let height = f32::from(viewport.height) - PANEL_TOP - BAR_SPACE;
        let rows = marks.iter().enumerate().map(|(index, mark)| {
            div()
                .flex()
                .items_start()
                .gap(px(8.0))
                .child(
                    canvas(
                        |_, _, _| (),
                        move |bounds, (), window, _| {
                            image_ink::paint_mark(bounds.center(), index + 1, 11.0, 1.0, window)
                        },
                    )
                    .flex_none()
                    .mt(px(3.0))
                    .size(px(22.0)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .px(px(8.0))
                        .py(px(4.0))
                        .rounded(px(radius::MD))
                        .border(hairline())
                        .border_color(p.alias_border_l2_darkmode_thin)
                        .text_sm()
                        .text_color(p.alias_label_primary)
                        .child(mark.note.clone()),
                )
                .child(
                    div()
                        .id(("image-viewer-remove", index))
                        .flex_none()
                        .mt(px(4.0))
                        .size(px(20.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .cursor_pointer()
                        .hover(|style| style.bg(p.alias_button_tool_bar_hover))
                        .on_click(cx.listener(move |hero, _, _, cx| hero.remove_mark(index, cx)))
                        .child(icon("close-outline").size(14.0).color(p.alias_label_secondary)),
                )
        });
        Some(
            div()
                .id("image-viewer-panel")
                .occlude()
                .absolute()
                .top(px(PANEL_TOP))
                .right(px(MARGIN / 2.0 - (1.0 - open) * (width + MARGIN)))
                .w(px(width))
                .max_h(px(height.max(120.0)))
                .flex()
                .flex_col()
                .gap(px(12.0))
                .p(px(16.0))
                .rounded(px(radius::LG))
                .border(hairline())
                .border_color(p.alias_border_l2_darkmode_thin)
                .bg(p.specific_input_major)
                .shadow(shadow)
                .overflow_y_scroll()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_mouse_up(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.alias_label_primary)
                        .child(SharedString::from(cx.t(NS, "native.imageViewer.annotations"))),
                )
                .children(rows)
                .into_any_element(),
        )
    }
}

/// What was done to a picture of the strip, as small signs in its corner.
pub(super) fn badge(item: &Shown) -> Option<AnyElement> {
    let sign = |glyph| icon(glyph).size(10.0).color(gpui::white()).into_any_element();
    let mut signs = Vec::new();
    if !item.ink.is_empty(Tool::Any) {
        signs.push(sign("edit-outline"));
    }
    if item.wish.background {
        signs.push(sign("sparkle"));
    }
    if let Some((width, height)) = item.wish.ratio.and_then(image_tools::sides) {
        let scale = 9.0 / width.max(height);
        signs.push(
            div()
                .w(px(width * scale))
                .h(px(height * scale))
                .rounded(px(1.5))
                .border(px(1.0))
                .border_color(gpui::white())
                .into_any_element(),
        );
    }
    (!signs.is_empty()).then(|| {
        div()
            .absolute()
            .left(px(3.0))
            .bottom(px(3.0))
            .flex()
            .items_center()
            .gap(px(3.0))
            .h(px(14.0))
            .px(px(4.0))
            .rounded_full()
            .bg(gpui::black().opacity(0.6))
            .children(signs)
            .into_any_element()
    })
}

/// A button of the toolbar, with a `label` or a `glyph` alone.
fn tool(
    id: &'static str,
    glyph: Option<&'static str>,
    label: SharedString,
    enabled: bool,
    active: bool,
    cx: &App,
) -> Stateful<Div> {
    let p = cx.theme().palette;
    let ink = if enabled { p.alias_label_primary } else { p.alias_label_tertiary };
    div()
        .id(id)
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .h(px(30.0))
        .min_w(px(30.0))
        .hit_slop(px(dsh_ui_prelude::touch::pick(0.0, 3.0)), dsh_ui_prelude::touch::slop(30.0))
        .when(!label.is_empty(), |button| button.px(px(9.0)))
        .rounded(px(radius::LG))
        .text_sm()
        .whitespace_nowrap()
        .text_color(ink)
        .when(active, |button| button.bg(p.alias_button_tool_bar_hover))
        .when(enabled, |button| {
            button.cursor_pointer().hover(|style| style.bg(p.alias_button_tool_bar_hover))
        })
        .children(glyph.map(|glyph| icon(glyph).size(16.0).color(ink)))
        .when(!label.is_empty(), |button| button.child(label))
}

/// A [`tool`] with both, or with its name in a hint when there is no room.
fn named(
    id: &'static str,
    glyph: &'static str,
    label: SharedString,
    enabled: bool,
    active: bool,
    narrow: bool,
    cx: &App,
) -> Stateful<Div> {
    if narrow {
        return tool(id, Some(glyph), "".into(), enabled, active, cx).child(hint(id, label, Side::Top));
    }
    tool(id, Some(glyph), label, enabled, active, cx)
}

fn divider(cx: &App) -> AnyElement {
    div()
        .flex_none()
        .w(hairline())
        .h(px(16.0))
        .mx(px(4.0))
        .bg(cx.theme().palette.alias_border_l2)
        .into_any_element()
}

/// Width of the notes panel in a window of the given width.
fn panel_width(viewport: f32) -> f32 {
    PANEL.min(viewport * 0.42)
}

/// The notes that say something, with the number of their mark.
pub(super) fn numbered(notes: &[((f32, f32), String)]) -> Vec<String> {
    notes
        .iter()
        .enumerate()
        .filter(|(_, (_, text))| !text.is_empty())
        .map(|(index, (_, text))| format!("{}. {text}", index + 1))
        .collect()
}

/// The image at full quality: the stored original of a generated one. A
/// missing original is a failure, never a silent smaller copy.
pub(super) async fn source(loaded: &Loaded) -> Result<(Vec<u8>, String), ()> {
    if let Some((session, original)) = &loaded.about.original {
        let media = original["mediaType"].as_str().ok_or(())?;
        let bytes = super::codex::original::read(session, original).await?;
        return Ok((bytes, media.to_owned()));
    }
    let file = crate::platform::blob_file(&loaded.blob, "image").ok_or(())?;
    let bytes = crate::platform::file_bytes(&file).await.ok_or(())?;
    Ok((bytes, loaded.blob.type_()))
}

/// The ending of files of `media` type.
fn ending(media: &str) -> &str {
    let kind = media.strip_prefix("image/").map(|kind| kind.trim_end_matches("+xml"));
    match kind {
        Some("jpeg") => "jpg",
        Some(kind) if !kind.is_empty() => kind,
        _ => "png",
    }
}

/// The file name of an image, with an ending when it has none.
pub(super) fn with_ending(name: &str, media: &str) -> String {
    let name = image_tools::file_name(name);
    if name.contains('.') { name } else { format!("{name}.{}", ending(media)) }
}

/// `name` for a picture that was written anew as `media`.
pub(super) fn renamed(name: &str, media: &str) -> String {
    let (stem, old) = name.rsplit_once('.').unwrap_or((name, ""));
    let fits = old.eq_ignore_ascii_case(ending(media))
        || media == "image/jpeg" && old.eq_ignore_ascii_case("jpeg");
    if fits { name.to_owned() } else { format!("{stem}.{}", ending(media)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOM: (f32, f32) = (1080.0, 800.0);

    fn room() -> Room {
        Room::new((ROOM.0, ROOM.1), 0.0, BAR_SPACE)
    }

    #[test]
    fn a_picture_fits_its_room_and_is_never_magnified_by_it() {
        let wide = room().frame((4000.0, 1000.0), &View::default(), 1.0);
        assert_eq!((wide.left, wide.width), (40.0, 1000.0));
        let small = room().frame((100.0, 50.0), &View::default(), 1.0);
        assert_eq!((small.scale, small.width), (1.0, 100.0));
    }

    #[test]
    fn zooming_keeps_the_point_under_the_pointer() {
        let natural = (4000.0, 2800.0);
        let frame = room().frame(natural, &View::default(), 1.0);
        let at = (400.0, 300.0);
        let before = frame.place(at);
        let view = frame.zoomed(3.0, at);
        let after = room().frame(natural, &view, 1.0).place(at);
        assert!((before.0 - after.0).abs() < 0.001, "{before:?} {after:?}");
        assert!((before.1 - after.1).abs() < 0.001, "{before:?} {after:?}");
        assert_eq!(frame.zoomed(0.5, at).zoom, 1.0);
        assert_eq!(frame.zoomed(0.5, at).pan, (0.0, 0.0));
    }

    #[test]
    fn a_picture_is_not_dragged_out_of_its_room() {
        let natural = (4000.0, 2800.0);
        let view = View { zoom: 2.0, pan: (9000.0, -9000.0), glide: None };
        let frame = room().frame(natural, &view, 1.0);
        assert!(frame.left <= 2.0 * MARGIN && frame.left + frame.width >= 1040.0);
        assert!(frame.top + frame.height >= ROOM.1 - BAR_SPACE - MARGIN);
    }

    #[test]
    fn notes_keep_the_number_of_their_mark() {
        let note = |text: &str| ((0.5, 0.5), text.to_owned());
        assert_eq!(numbered(&[note("red"), note(""), note("blue")]), ["1. red", "3. blue"]);
    }

    #[test]
    fn a_rewritten_picture_has_the_ending_of_its_kind() {
        assert_eq!(renamed("a.webp", "image/png"), "a.png");
        assert_eq!(renamed("a.JPEG", "image/jpeg"), "a.JPEG");
        assert_eq!(with_ending("cat", "image/jpeg"), "cat.jpg");
    }
}
