//! A sent message on its way from the message box to its place in the chat.
//!
//! The message starts as the text and the field it was typed in, and becomes
//! its bubble on the way up. The messages before it move up with it, and in a
//! new chat the message box moves down to its seat.

use std::cell::RefCell;

use dsh_client_ui_core::spring::Spring;
use gpui::{
    AnyElement, App, AvailableSpace, Bounds, ContentMask, Corners, Element, ElementId,
    GlobalElementId, Hsla, InspectorElementId, IntoElement, LayoutId, ListState, Pixels, Point,
    SharedString, Style, Window, fill, point, px, relative, size,
};

/// Padding of a message bubble around its text.
pub(super) const BUBBLE_PAD: (f32, f32) = (16.0, 10.0);
pub(super) const BUBBLE_RADIUS: f32 = 20.0;
/// Seconds the message takes upward and sideways. It is in line before it is
/// up, so its path bends.
const RISE: f32 = 0.56;
const SIDEWAYS: f32 = 0.44;
/// The scale of the springs, which rest a 200th of a unit from their target.
const WHOLE: f32 = 100.0;
/// How much older than its echo a committed row may be, in ms.
const CLOCK_SLACK: i64 = 2_000;

/// Where the draft stands in the window.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Origin {
    /// The visible part of the field.
    pub field: Bounds<Pixels>,
    /// Top left corner of the text.
    pub text: Point<Pixels>,
}

/// The chat a message is sent into.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Sent {
    New,
    /// No turn runs, so the running line comes with the message.
    Resting,
    /// The running line is there and makes room for the message.
    Running,
}

struct Flight {
    echo: String,
    text: SharedString,
    time: i64,
    from: Origin,
    /// Where each attachment stood in the message box.
    files: Vec<Option<Bounds<Pixels>>>,
    /// Sideways and upward, from the first draw of the row.
    motion: Option<(Spring, Spring)>,
    /// Height by which the transcript reaches below its seat at the start.
    lift: Option<f32>,
    /// Height of the rows the message adds to the transcript.
    room: f32,
    /// The first message of a chat: the box moves from the middle to the bottom.
    home: bool,
    /// The running line stood where the message goes.
    pushes: bool,
    seat: Option<Spring>,
}

/// Seconds the message box takes between the home page and a chat.
const MOVE: f32 = 0.42;

/// A page with a message box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Page {
    Home,
    Chat,
}

/// The way of the message box from one page to the other.
struct Move {
    from: Point<Pixels>,
    spring: Spring,
}

#[derive(Default)]
struct Pages {
    shown: Option<Page>,
    /// Where the message box was drawn last.
    at: Option<Point<Pixels>>,
    glide: Option<Move>,
}

thread_local! {
    static FLIGHT: RefCell<Option<Flight>> = const { RefCell::new(None) };
    /// Where the message box last stood on the home page.
    static HOME_SEAT: RefCell<Option<Point<Pixels>>> = const { RefCell::new(None) };
    static PAGES: RefCell<Pages> = RefCell::default();
}

/// The window is about to draw `page`; `None` for one without a message box.
pub(super) fn page(page: Option<Page>) {
    let sent = FLIGHT.with_borrow(|flight| {
        flight.as_ref().is_some_and(|flight| flight.home && flight.seat.as_ref().is_none_or(|seat| !seat.resting()))
    });
    PAGES.with_borrow_mut(|pages| {
        if pages.shown == page {
            return;
        }
        let between = pages.shown.is_some() && page.is_some();
        pages.shown = page;
        let from = pages.at.filter(|_| between && !sent && !super::motion::reduced());
        pages.glide = from.map(|from| {
            let mut spring = Spring::from_duration(0.0, MOVE, 0.0);
            spring.set_target(WHOLE);
            Move { from, spring }
        });
        if page.is_none() {
            pages.at = None;
        }
    });
}

/// How far the message box is on its way to the page shown, 0 to 1.
pub(super) fn arrived() -> f32 {
    PAGES.with_borrow(|pages| pages.glide.as_ref().map_or(1.0, |glide| (glide.spring.value() / WHOLE).clamp(0.0, 1.0)))
}

fn spring(seconds: f32) -> Spring {
    let mut spring = Spring::from_duration(0.0, seconds, 0.08);
    spring.set_target(WHOLE);
    spring
}

/// The message sent as `request` is about to leave the field at `from`, and its
/// attachments the places `files`.
pub(super) fn launch(
    request: &str,
    text: SharedString,
    time: i64,
    from: Origin,
    files: Vec<Option<Bounds<Pixels>>>,
    into: Sent,
) {
    let empty = text.is_empty() && files.is_empty();
    let still = super::motion::reduced() || empty || from.field.size.width <= px(0.0);
    FLIGHT.set((!still).then(|| Flight {
        echo: format!("echo:{request}"),
        text,
        time,
        from,
        files,
        motion: None,
        lift: None,
        room: 0.0,
        home: into == Sent::New,
        pushes: into == Sent::Running,
        seat: None,
    }));
}

/// The message stays in the field after all.
pub(super) fn cancel() {
    FLIGHT.set(None);
}

/// How a transcript row takes part in the flight.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Part {
    /// It is another message.
    None,
    Flying,
    /// It arrived, so it needs no other entrance.
    Landed,
}

/// The echo flies, and so does the saved row that takes its place.
pub(super) fn part(key: &str, text: &str, time: Option<i64>) -> Part {
    FLIGHT.with_borrow(|flight| {
        let Some(flight) = flight else { return Part::None };
        let same = flight.echo == key
            || flight.text == text && time.is_some_and(|time| time + CLOCK_SLACK >= flight.time);
        match flight.motion {
            _ if !same => Part::None,
            Some((x, y)) if x.resting() && y.resting() => Part::Landed,
            _ => Part::Flying,
        }
    })
}

/// How far the message is, sideways and upward, 0..1 but for a small overshoot.
fn advance() -> Option<(Origin, f32, f32)> {
    FLIGHT.with_borrow_mut(|flight| {
        let flight = flight.as_mut()?;
        let (x, y) = flight.motion.get_or_insert_with(|| (spring(SIDEWAYS), spring(RISE)));
        x.tick();
        y.tick();
        Some((flight.from, x.value() / WHOLE, y.value() / WHOLE))
    })
}

fn between(from: Pixels, to: Pixels, t: f32) -> Pixels {
    from + (to - from) * t
}

/// The bubble's outline on the way from the field to `to`.
fn outline(field: Bounds<Pixels>, to: Bounds<Pixels>, x: f32, y: f32) -> Bounds<Pixels> {
    Bounds::from_corners(
        point(between(field.left(), to.left(), x), between(field.top(), to.top(), y)),
        point(between(field.right(), to.right(), x), between(field.bottom(), to.bottom(), y)),
    )
}

/// The attachment `index` of the message that flies, drawn on its way from the
/// message box to its place. `picture` changes its size and shape on the way;
/// another `item` keeps them.
pub(super) fn carry(
    index: usize,
    item: AnyElement,
    picture: Option<(std::sync::Arc<gpui::RenderImage>, Pixels)>,
) -> AnyElement {
    Carry { index, item: Some(item), picture, top: Top::default() }.into_any_element()
}

struct Carry {
    index: usize,
    item: Option<AnyElement>,
    picture: Option<(std::sync::Arc<gpui::RenderImage>, Pixels)>,
    top: Top,
}

impl IntoElement for Carry {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl Element for Carry {
    type RequestLayoutState = Option<AnyElement>;
    type PrepaintState = Option<AnyElement>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let item = self.item.take().expect("an element is laid out once");
        let mut item = Clipped { child: item, top: self.top.clone() }.into_any_element();
        (item.request_layout(window, cx), Some(item))
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        place: Bounds<Pixels>,
        item: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement> {
        let mut item = item.take()?;
        let start = FLIGHT.with_borrow(|flight| *flight.as_ref()?.files.get(self.index)?);
        let Some((start, (_, x, y))) = start.zip(advance()) else {
            item.prepaint(window, cx);
            return Some(item);
        };
        window.request_frame_here();
        let top = window.sight().top();
        self.top.set(Some(top));
        match self.picture.take() {
            Some((picture, corner)) => {
                // Its size follows the way up, so it grows as it leaves the box.
                let width = between(start.size.width, place.size.width, y);
                let height = between(start.size.height, place.size.height, y);
                let center = point(
                    between(start.center().x, place.center().x, x),
                    between(start.center().y, place.center().y, y),
                );
                let now = Bounds::centered_at(center, size(width, height));
                let drawn = gpui::canvas(
                    |_, _, _| (),
                    move |_, (), window, _| super::photo::paint(&picture, now, corner, 1.0, window),
                )
                .into_any_element();
                let top = Top::new(std::cell::Cell::new(Some(top)));
                let mut drawn = Clipped { child: drawn, top }.into_any_element();
                drawn.layout_as_root(AvailableSpace::min_size(), window, cx);
                window.defer_draw(drawn, Point::default(), 1);
            }
            None => {
                let mut offset = window.element_offset();
                offset.x += (start.left() - place.left()) * (1.0 - x);
                offset.y += (start.top() - place.top()) * (1.0 - y);
                window.defer_draw(item, offset, 1);
            }
        }
        None
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        item: &mut Option<AnyElement>,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(item) = item {
            item.paint(window, cx);
        }
    }
}

/// `bubble`, whose text is padded by [`BUBBLE_PAD`], drawn on its way to its
/// place over everything but the menus. It has no background of its own.
pub(super) fn fly(bubble: AnyElement, color: Hsla) -> AnyElement {
    Fly { bubble: Some(Body { bubble, color, outline: Default::default() }), top: Top::default() }.into_any_element()
}

type Outline = std::rc::Rc<std::cell::Cell<Option<(Bounds<Pixels>, f32)>>>;

struct Fly {
    bubble: Option<Body>,
    top: Top,
}

/// The bubble as it is painted, after everything in the transcript.
struct Body {
    bubble: AnyElement,
    color: Hsla,
    outline: Outline,
}

impl IntoElement for Fly {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl Element for Fly {
    type RequestLayoutState = (Option<AnyElement>, Outline);
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let body = self.bubble.take().expect("an element is laid out once");
        let outline = body.outline.clone();
        let mut body = Clipped { child: body.into_any_element(), top: self.top.clone() }.into_any_element();
        (body.request_layout(window, cx), (Some(body), outline))
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        place: Bounds<Pixels>,
        (body, shape): &mut Self::RequestLayoutState,
        window: &mut Window,
        _: &mut App,
    ) {
        let Some(body) = body.take() else { return };
        self.top.set(Some(window.sight().top()));
        let mut offset = window.element_offset();
        if let Some((from, x, y)) = advance() {
            offset.x += (from.text.x - px(BUBBLE_PAD.0) - place.left()) * (1.0 - x);
            offset.y += (from.text.y - px(BUBBLE_PAD.1) - place.top()) * (1.0 - y);
            shape.set(Some((outline(from.field, place, x, y), (0.55 + 4.0 * y).min(1.0))));
        }
        window.defer_draw(body, offset, 1);
        // One more after the last step draws the row in its place.
        window.request_frame_here();
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        (): &mut (),
        _: &mut Window,
        _: &mut App,
    ) {
    }
}

impl IntoElement for Body {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl Element for Body {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.bubble.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.bubble.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut (),
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let (outline, shown) = self.outline.get().unwrap_or((bounds, 1.0));
        let radius = px(BUBBLE_RADIUS).min(outline.size.height / 2.0);
        window.paint_quad(fill(outline, self.color.opacity(shown)).corner_radii(Corners::all(radius)));
        self.bubble.paint(window, cx);
    }
}

/// The top edge of the transcript, which a flying message never crosses.
type Top = std::rc::Rc<std::cell::Cell<Option<Pixels>>>;

/// `child`, drawn over everything but kept below [`Top`]: a draw deferred
/// out of the transcript is otherwise not clipped, so a tall message would
/// cover the chat's header on its way up.
struct Clipped {
    child: AnyElement,
    top: Top,
}

impl Clipped {
    fn mask(&self, window: &Window) -> Option<ContentMask<Pixels>> {
        let top = self.top.get()?;
        let view = window.viewport_size();
        Some(ContentMask { bounds: Bounds::from_corners(point(px(0.0), top), point(view.width, view.height)) })
    }
}

impl IntoElement for Clipped {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl Element for Clipped {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let mask = self.mask(window);
        window.with_content_mask(mask, |window| self.child.prepaint(window, cx));
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        (): &mut (),
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let mask = self.mask(window);
        window.with_content_mask(mask, |window| self.child.paint(window, cx));
    }
}

/// Whether the message that flies goes above the running line.
pub(super) fn pushes() -> bool {
    FLIGHT.with_borrow(|flight| flight.as_ref().is_some_and(|flight| flight.pushes))
}

/// The running line. It goes down to its place as a message arrives above it.
pub(super) fn pushed(row: AnyElement) -> AnyElement {
    Pushed { row }.into_any_element()
}

struct Pushed {
    row: AnyElement,
}

impl IntoElement for Pushed {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl Element for Pushed {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.row.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let above = FLIGHT.with_borrow(|flight| {
            let flight = flight.as_ref().filter(|flight| flight.pushes)?;
            let y = flight.motion.map_or(0.0, |(_, y)| if y.resting() { 1.0 } else { y.value() / WHOLE });
            (y < 1.0).then_some(flight.room * (1.0 - y))
        });
        // It stays in its place when the message overshoots.
        let above = whole(above.unwrap_or(0.0).max(0.0), window);
        if part_flies() {
            window.request_frame_here();
        }
        window.with_element_offset(point(px(0.0), -above), |window| self.row.prepaint(window, cx));
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        (): &mut (),
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.row.paint(window, cx);
    }
}

/// `points` in whole pixels of the display, as the list places its rows.
fn whole(points: f32, window: &Window) -> Pixels {
    let scale = window.scale_factor();
    px((points * scale).round() / scale)
}

/// Whether a message is on its way that moves the running line.
fn part_flies() -> bool {
    FLIGHT.with_borrow(|flight| {
        flight.as_ref().is_some_and(|flight| {
            flight.pushes && flight.motion.is_none_or(|(x, y)| !(x.resting() && y.resting()))
        })
    })
}

/// The transcript, whose earlier messages move up with the one that flies.
/// `added` measures the rows that message adds, at the given width.
pub(super) fn glide(
    state: ListState,
    list: AnyElement,
    added: impl FnOnce(Pixels, &mut Window, &mut App) -> Option<Pixels> + 'static,
) -> AnyElement {
    Glide { state, list, added: Some(Box::new(added)) }.into_any_element()
}

struct Glide {
    state: ListState,
    list: AnyElement,
    added: Option<Box<dyn FnOnce(Pixels, &mut Window, &mut App) -> Option<Pixels>>>,
}

impl Glide {
    /// How far the transcript reaches below its seat now.
    fn lift(&mut self, seat: Bounds<Pixels>, window: &mut Window, cx: &mut App) -> Pixels {
        let lift = FLIGHT.with_borrow(|flight| Some(flight.as_ref().filter(|flight| !flight.home)?.lift));
        let lift = match lift {
            None => return px(0.0),
            Some(Some(lift)) => lift,
            Some(None) => {
                let before = self.state.viewport_bounds();
                let added = self.added.take().filter(|_| before.size.height > px(0.0));
                let Some(added) = added.and_then(|added| added(seat.size.width, window, cx)) else {
                    return px(0.0);
                };
                let lift = f32::from(added - (seat.bottom() - before.bottom()));
                FLIGHT.with_borrow_mut(|flight| {
                    if let Some(flight) = flight {
                        flight.lift = Some(lift);
                        flight.room = f32::from(added);
                    }
                });
                lift
            }
        };
        // The rows come after this. The message moves on here, so that the chat
        // goes up in the same frame as the line below the message goes down.
        let y = advance().map_or(1.0, |(_, _, y)| y);
        whole(lift * (1.0 - if pushes() { y.min(1.0) } else { y }), window)
    }
}

impl IntoElement for Glide {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl Element for Glide {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style { flex_grow: 1.0, flex_shrink: 1.0, flex_basis: px(0.0).into(), ..Style::default() };
        style.size.width = relative(1.0).into();
        style.min_size.height = px(0.0).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let height = (bounds.size.height + self.lift(bounds, window, cx)).max(px(0.0));
        let space = size(
            AvailableSpace::Definite(bounds.size.width),
            AvailableSpace::Definite(height),
        );
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            self.list.prepaint_as_root(bounds.origin, space, window, cx);
        });
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut (),
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        window.with_content_mask(Some(ContentMask { bounds }), |window| self.list.paint(window, cx));
    }
}

/// The message box in its seat on the home page or in a chat.
/// `None` in a place of its own, such as a side chat.
pub(super) fn seat(composer: AnyElement, page: Option<Page>) -> AnyElement {
    Seat { composer, page }.into_any_element()
}

struct Seat {
    composer: AnyElement,
    page: Option<Page>,
}

impl Seat {
    /// How far from `place` the box still is.
    fn offset(&self, place: Point<Pixels>, window: &Window) -> Point<Pixels> {
        let Some(page) = self.page else {
            return Point::default();
        };
        let glided = PAGES.with_borrow_mut(|pages| {
            let glide = pages.glide.as_mut()?;
            if !glide.spring.tick() {
                pages.glide = None;
                return None;
            }
            Some((glide.from, glide.spring.value() / WHOLE))
        });
        let offset = match glided {
            Some((from, t)) => {
                window.request_motion_frame();
                (from - place) * (1.0 - t)
            }
            None if page == Page::Chat => self.sent(place, window),
            None => Point::default(),
        };
        if page == Page::Home {
            HOME_SEAT.set(Some(place + offset));
        }
        PAGES.with_borrow_mut(|pages| pages.at = Some(place + offset));
        offset
    }

    /// [`Self::offset`] of the box whose first message is on its way.
    fn sent(&self, place: Point<Pixels>, window: &Window) -> Point<Pixels> {
        let moving = FLIGHT.with_borrow_mut(|flight| {
            let spring = flight.as_mut().filter(|flight| flight.home)?.seat.get_or_insert_with(|| spring(RISE));
            spring.tick().then(|| spring.value() / WHOLE)
        });
        let Some((from, t)) = HOME_SEAT.with_borrow(|seat| *seat).zip(moving) else {
            return Point::default();
        };
        window.request_motion_frame();
        point((from.x - place.x) * (1.0 - t), (from.y - place.y) * (1.0 - t))
    }
}

impl IntoElement for Seat {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl Element for Seat {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.composer.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let offset = self.offset(bounds.origin, window);
        window.with_element_offset(offset, |window| self.composer.prepaint(window, cx));
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        (): &mut (),
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.composer.paint(window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Context, InteractiveElement, ListAlignment, ParentElement, Render, Styled, TestAppContext, VisualTestContext, div, list};
    use std::{cell::Cell, rc::Rc, time::Duration};

    /// A chat of 40 px messages over a message box, and the home page before it.
    struct Chat {
        list: ListState,
        messages: Vec<SharedString>,
        /// Whether a turn runs, with its line below the messages.
        running: bool,
        field: Rc<Cell<Origin>>,
    }

    impl Render for Chat {
        fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let home = self.messages.is_empty();
            super::page(Some(if home { Page::Home } else { Page::Chat }));
            let field = self.field.clone();
            let composer = div().w_full().h(px(50.0)).debug_selector(|| "box".into()).child(
                gpui::canvas(
                    move |bounds: Bounds<Pixels>, _, _| {
                        field.set(Origin { field: bounds, text: bounds.origin + point(px(14.0), px(4.0)) })
                    },
                    |_, (), _, _| {},
                )
                .size_full(),
            );
            let page = div().size_full().flex().flex_col();
            if home {
                return page.pt(px(100.0)).child(seat(composer.into_any_element(), Some(Page::Home)));
            }
            let messages = self.messages.clone();
            self.list.scroll_to(gpui::ListOffset { item_ix: self.list.item_count(), offset_in_item: px(0.0) });
            let row = move |at: usize| {
                let Some(text) = messages.get(at).cloned() else {
                    return pushed(div().w_full().h(px(40.0)).debug_selector(|| "line".into()).into_any_element());
                };
                let name = text.clone();
                let bubble = div().px(px(16.0)).h(px(40.0)).debug_selector(move || name.to_string()).child(text.clone());
                let bubble = bubble.into_any_element();
                let flies = part(&format!("echo:{text}"), &text, None) == Part::Flying;
                div().w_full().flex().justify_end().child(if flies { fly(bubble, gpui::black()) } else { bubble }).into_any_element()
            };
            let rows = row.clone();
            let last = self.messages.len() - 1;
            let added = move |width, window: &mut Window, cx: &mut App| {
                let space = size(AvailableSpace::Definite(width), AvailableSpace::MinContent);
                Some(row(last).layout_as_root(space, window, cx).height)
            };
            let _ = window;
            let rows = list(self.list.clone(), move |at, _, _| rows(at)).size_full();
            page.child(glide(self.list.clone(), rows.into_any_element(), added))
                .child(seat(composer.into_any_element(), Some(Page::Chat)))
        }
    }

    fn chat(messages: usize, cx: &mut TestAppContext) -> (gpui::Entity<Chat>, &mut VisualTestContext) {
        FLIGHT.set(None);
        PAGES.take();
        // As in the app: what moves in a frame shows one moment.
        dsh_client_ui_core::spring::follow_clock(gpui::frame_now);
        let (view, cx) = cx.add_window_view(|_, _| Chat {
            list: ListState::new(messages, ListAlignment::Top, px(200.0)),
            messages: (0..messages).map(|at| format!("m{at}").into()).collect(),
            running: false,
            field: Rc::default(),
        });
        cx.simulate_resize(size(px(400.0), px(300.0)));
        cx.run_until_parked();
        (view, cx)
    }

    /// Send a message, and give the tops of it, of the message before it and of
    /// the box in every frame until it is in its place.
    fn send(
        view: &gpui::Entity<Chat>,
        cx: &mut VisualTestContext,
        each: impl Fn(&mut VisualTestContext),
    ) -> Vec<(f32, f32, f32)> {
        view.update(cx, |chat, cx| {
            let into = match (chat.messages.is_empty(), chat.running) {
                (true, _) => Sent::New,
                (false, false) => Sent::Resting,
                (false, true) => Sent::Running,
            };
            launch("new", "new".into(), 0, chat.field.get(), Vec::new(), into);
            let count = chat.messages.len();
            chat.messages.push("new".into());
            chat.list.splice(count..count, 1);
            cx.notify();
        });
        let mut frames = Vec::new();
        for _ in 0..200 {
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
            let mut top = |name| cx.debug_bounds(name).map_or(0.0, |bounds| f32::from(bounds.top()));
            frames.push((top("new"), top("m19"), top("box")));
            each(cx);
            if part("echo:new", "new", None) == Part::Landed {
                break;
            }
            std::thread::sleep(Duration::from_millis(8));
        }
        frames
    }

    fn smooth(values: impl Iterator<Item = f32>, most: f32) {
        let values: Vec<f32> = values.collect();
        assert!(values.windows(2).all(|pair| (pair[1] - pair[0]).abs() < most), "{values:?}");
    }

    #[gpui::test]
    fn a_message_rises_from_the_box_and_takes_the_chat_with_it(cx: &mut TestAppContext) {
        let (view, cx) = chat(20, cx);
        let before = cx.debug_bounds("m19").unwrap().top();
        let box_top = f32::from(cx.debug_bounds("box").unwrap().top());
        let frames = send(&view, cx, |_| {});
        assert!(frames.len() > 5, "it takes time");
        // The text starts where it was typed, and lands above the box.
        assert!((frames[0].0 - (box_top + 4.0 - BUBBLE_PAD.1)).abs() < 8.0, "{frames:?}");
        let last = frames.last().unwrap();
        assert_eq!((last.0, last.1), (box_top - 40.0, box_top - 80.0));
        // The earlier messages start where they were.
        assert!((frames[0].1 - f32::from(before)).abs() < 8.0, "{frames:?}");
        smooth(frames.iter().map(|frame| frame.0), 25.0);
        smooth(frames.iter().map(|frame| frame.1), 20.0);
        assert!(frames.iter().all(|frame| frame.2 == box_top));
    }

    #[gpui::test]
    fn a_message_sent_into_a_turn_moves_its_line_once(cx: &mut TestAppContext) {
        // In a short chat the line makes room; in a full one the chat does.
        for (messages, from, to) in [(3, 120.0, 160.0), (20, 210.0, 210.0)] {
            let (view, cx) = chat(messages, cx);
            view.update(cx, |chat, cx| {
                chat.running = true;
                chat.list.splice(messages..messages, 1);
                cx.notify();
            });
            cx.run_until_parked();
            let line = |cx: &mut VisualTestContext| f32::from(cx.debug_bounds("line").unwrap().top());
            assert_eq!(line(cx), from);
            let lines = Rc::new(std::cell::RefCell::new(Vec::new()));
            let seen = lines.clone();
            let frames = send(&view, cx, |cx| seen.borrow_mut().push(line(cx)));
            assert!(frames.len() > 5, "it takes time");
            let lines = lines.take();
            assert!((lines[0] - from).abs() < 4.0, "it starts where it was: {lines:?}");
            assert_eq!(lines.last(), Some(&to));
            let farthest = lines.iter().copied().fold(from, f32::max);
            assert!(farthest < to + 0.1, "it does not go beyond its place: {lines:?}");
            assert!(lines.windows(2).all(|pair| pair[1] > pair[0] - 0.1), "it never turns back: {lines:?}");
            smooth(lines.into_iter(), 20.0);
        }
    }

    #[gpui::test]
    fn the_first_message_moves_the_box_to_the_bottom(cx: &mut TestAppContext) {
        let (view, cx) = chat(0, cx);
        let home = f32::from(cx.debug_bounds("box").unwrap().top());
        assert_eq!(home, 100.0);
        let frames = send(&view, cx, |_| {});
        assert!((frames[0].2 - home).abs() < 20.0, "{frames:?}");
        let (lift, _, top) = *frames.last().unwrap();
        // The last sample can fall just before the end on a busy machine.
        assert!(lift == 0.0 && (top - 250.0).abs() < 0.5, "{frames:?}");
        smooth(frames.iter().map(|frame| frame.2), 60.0);
    }

    #[gpui::test]
    fn the_box_glides_between_the_home_page_and_a_chat(cx: &mut TestAppContext) {
        let (view, cx) = chat(3, cx);
        for (messages, from, to) in [(vec![], 250.0, 100.0), (vec!["m0".into()], 100.0, 250.0)] {
            view.update(cx, |chat, cx| {
                let before = chat.messages.len();
                chat.list.splice(0..before, messages.len());
                chat.messages = messages;
                cx.notify();
            });
            let mut tops = Vec::new();
            for _ in 0..100 {
                cx.update(|window, _| window.refresh());
                cx.run_until_parked();
                tops.push(f32::from(cx.debug_bounds("box").unwrap().top()));
                std::thread::sleep(Duration::from_millis(8));
            }
            assert!((tops[0] - from).abs() < 20.0, "it starts where it was: {tops:?}");
            assert_eq!(tops.last(), Some(&to));
            smooth(tops.into_iter(), 30.0);
        }
        assert_eq!(arrived(), 1.0);
    }

    #[test]
    fn only_the_sent_message_flies() {
        let from = Origin { field: Bounds::new(Point::default(), size(px(100.0), px(40.0))), text: Point::default() };
        launch("r1", "hello".into(), 10_000, from, Vec::new(), Sent::Resting);
        assert_eq!(part("echo:r1", "hello", Some(10_000)), Part::Flying);
        // The saved row takes over; the same words sent earlier do not move.
        assert_eq!(part("event:9", "hello", Some(10_500)), Part::Flying);
        assert_eq!(part("event:2", "hello", Some(4_000)), Part::None);
        assert_eq!(part("event:9", "other", Some(10_500)), Part::None);
        cancel();
        assert_eq!(part("echo:r1", "hello", Some(10_000)), Part::None);
    }
}
