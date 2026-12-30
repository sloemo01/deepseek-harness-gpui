//! Going between Chat, Trajectory and a plugin's view: the line under the tabs
//! glides, the page being left fades out and the next one comes in from the side
//! of its tab. One picture shows one page only.

use std::{cell::Cell, cell::RefCell, rc::Rc, time::Duration};

use dsh_client_ui_core::layout::metrics::motion::cubic_bezier;
use dsh_ui_prelude::ActiveTheme;
use gpui::{
    AnyElement, App, Bounds, ContentMask, Context, Element, ElementId, Entity, GlobalElementId,
    HitboxBehavior, InspectorElementId, Instant, IntoElement, LayoutId, PaintMotion, Pixels, Rgba,
    Styled, Window, canvas, div, fill, point, prelude::*, px, size,
};

use super::Hero;
use dsh_client_ui_trajectory::units::u142a::TrajectoryView;

/// Seconds that the page being left stays while the rows are not there yet.
const WAIT: f32 = 0.2;
/// Seconds that the page being left takes to go, and the next one to come.
pub(super) const OUT: f32 = 0.09;
pub(super) const IN: f32 = 0.22;
/// Seconds that rows take to show on a page that came without them.
const ROWS: f32 = 0.18;
/// How far the pages move.
pub(super) const AWAY: f32 = 8.0;
pub(super) const FROM: f32 = 16.0;
/// How long a Trajectory that was left may hold what it draws.
const HOLD: Duration = Duration::from_millis(300);
/// Seconds that the line under the tabs glides, and the names change colour.
const GLIDE: f32 = 0.24;
const TINT: f32 = 0.16;

pub(super) fn reduced() -> bool {
    #[cfg(test)]
    if tests::REDUCED.get() {
        return true;
    }
    super::motion::reduced()
}

pub(super) fn since(from: Instant, now: Instant) -> f32 {
    now.saturating_duration_since(from).as_secs_f32()
}

pub(super) fn curve(t: f32) -> f32 {
    cubic_bezier((0.2, 0.8, 0.2, 1.0), t.clamp(0.0, 1.0))
}

/// How the page being left goes.
pub(super) fn fall(t: f32) -> f32 {
    cubic_bezier((0.42, 0.0, 1.0, 1.0), t.clamp(0.0, 1.0))
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) enum Page {
    #[default]
    Chat,
    Trajectory,
    Plugin(String),
}

impl Page {
    /// Its place among the tabs.
    fn order(&self) -> i8 {
        match self {
            Page::Chat => 0,
            Page::Trajectory => 1,
            Page::Plugin(_) => 2,
        }
    }
}

/// The page that a picture shows, and how.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Shown {
    pub(super) page: Page,
    pub(super) opacity: f32,
    pub(super) shift: f32,
    /// On its way out, so it takes no clicks.
    pub(super) leaving: bool,
    /// How much of the ledger is still covered, for rows that come late.
    pub(super) veil: f32,
}

impl Shown {
    fn rest(page: Page) -> Self {
        Self {
            page,
            opacity: 1.0,
            shift: 0.0,
            leaving: false,
            veil: 0.0,
        }
    }

    /// The plugin's view that shows.
    pub(super) fn plugin(&self) -> Option<String> {
        match &self.page {
            Page::Plugin(id) => Some(id.clone()),
            _ => None,
        }
    }

    /// `element`, which belongs to this page, as this picture shows it.
    pub(super) fn moved(&self, element: impl IntoElement) -> Moved {
        Moved::new(element, self.opacity, self.shift, self.leaving)
    }

    /// [`Self::moved`], for what fades with the page and stays in its place.
    pub(super) fn faded(&self, element: impl IntoElement) -> Moved {
        Moved {
            shift: 0.0,
            blocks: false,
            ..self.moved(element)
        }
    }
}

struct Leave {
    shown: Shown,
    since: Option<Instant>,
    /// Whether it stays until the rows of the next page are there.
    waits: bool,
}

struct Change {
    leave: Option<Leave>,
    clicked: Instant,
    came: Option<Instant>,
    /// Opacity and offset that the next page starts with.
    from: (f32, f32),
    way: f32,
    /// The next page showed without its rows.
    bare: bool,
    veil: Option<Instant>,
}

/// Which page shows, and the way to the next one.
pub(super) struct TabChange {
    pub(super) line: Line,
    session: Option<String>,
    target: Page,
    drawn: Shown,
    change: Option<Change>,
    /// What a Trajectory that was left still draws.
    left: Option<Entity<TrajectoryView>>,
    generation: u64,
}

impl Default for TabChange {
    fn default() -> Self {
        Self {
            line: Line::default(),
            session: None,
            target: Page::Chat,
            drawn: Shown::rest(Page::Chat),
            change: None,
            left: None,
            generation: 0,
        }
    }
}

impl TabChange {
    /// Keep drawing `view`, whose stream just ended. A view without rows does
    /// not replace one that has them.
    pub(super) fn hold(&mut self, view: Entity<TrajectoryView>, laid: bool) {
        if laid || self.left.is_none() {
            self.left = Some(view);
        }
    }

    /// Whether the last picture showed the Trajectory page.
    pub(super) fn trajectory_shows(&self) -> bool {
        self.drawn.page == Page::Trajectory
    }

    /// No chat is in the picture now; the next one shows its page at once.
    pub(super) fn leave_page(&mut self) {
        self.session = None;
        self.jump(Page::Chat);
    }

    /// Show `page` at once.
    fn jump(&mut self, page: Page) {
        self.target = page.clone();
        self.drawn = Shown::rest(page);
        self.change = None;
        self.left = None;
    }

    /// Head for `page`, from whatever the last picture showed.
    fn head_for(&mut self, page: Page, now: Instant) {
        self.target = page.clone();
        self.generation += 1;
        let drawn = self.drawn.clone();
        let way = f32::from((page.order() - drawn.page.order()).signum());
        let mut change = Change {
            leave: None,
            clicked: now,
            came: None,
            from: (0.0, FROM * way),
            way,
            bare: false,
            veil: None,
        };
        if drawn.page == page {
            if drawn.opacity >= 1.0 && drawn.shift == 0.0 {
                self.change = None;
                self.drawn = Shown::rest(page);
                return;
            }
            change.from = (drawn.opacity, drawn.shift);
        } else {
            let waits = page == Page::Trajectory && drawn.opacity >= 1.0;
            change.leave = Some(Leave {
                shown: drawn,
                since: None,
                waits,
            });
        }
        self.change = Some(change);
    }

    /// The picture at `now`, and whether another one has to follow. `ready`
    /// says that the rows of the page headed for are there.
    fn at(&mut self, ready: bool, now: Instant) -> (Shown, bool) {
        let rest = Shown::rest(self.target.clone());
        let Some(change) = &mut self.change else {
            self.drawn = rest.clone();
            return (rest, false);
        };
        if let Some(leave) = &mut change.leave {
            if leave.since.is_none() && leave.waits && !ready && since(change.clicked, now) < WAIT {
                self.drawn = leave.shown.clone();
                return (self.drawn.clone(), true);
            }
            let started = *leave.since.get_or_insert(now);
            // A plugin's page is a web view, which does not fade.
            let out = if matches!(leave.shown.page, Page::Plugin(_)) {
                0.0
            } else {
                OUT
            };
            let passed = since(started, now);
            if passed < out {
                let t = fall(passed / out);
                let from = &leave.shown;
                self.drawn = Shown {
                    page: from.page.clone(),
                    opacity: from.opacity * (1.0 - t),
                    shift: from.shift + (-AWAY * change.way - from.shift) * t,
                    leaving: true,
                    veil: 0.0,
                };
                return (self.drawn.clone(), true);
            }
            change.leave = None;
        }
        if matches!(self.target, Page::Plugin(_)) {
            self.change = None;
            self.drawn = rest.clone();
            return (rest, false);
        }
        let passed = since(*change.came.get_or_insert(now), now);
        let arrived = passed >= IN;
        let t = if arrived { 1.0 } else { curve(passed / IN) };
        let mut shown = Shown {
            opacity: change.from.0 + (1.0 - change.from.0) * t,
            shift: change.from.1 * (1.0 - t),
            ..rest
        };
        let waiting = self.target == Page::Trajectory && !ready;
        change.bare |= waiting;
        let mut uncovering = false;
        if change.bare && !waiting {
            let passed = since(*change.veil.get_or_insert(now), now);
            if passed < ROWS {
                shown.veil = 1.0 - super::switching::ease(passed / ROWS);
                uncovering = true;
            }
        }
        if arrived && !waiting && !uncovering {
            self.change = None;
        }
        self.drawn = shown.clone();
        (shown, !arrived || uncovering)
    }
}

impl Hero {
    /// The page that this picture shows.
    pub(super) fn tab_page(&mut self, window: &Window, cx: &mut Context<Self>) -> Shown {
        let page = if self.trajectory.is_some() {
            Page::Trajectory
        } else {
            self.plugin_view.clone().map_or(Page::Chat, Page::Plugin)
        };
        let ready = self.trajectory_laid() || self.tab_change.left.is_some();
        let now = gpui::frame_now();
        let embedded = self.embedded();
        let tabs = &mut self.tab_change;
        // Another chat moves as `switching` says.
        if tabs.session != self.turn.session {
            tabs.session.clone_from(&self.turn.session);
            tabs.line.forget();
            tabs.jump(page);
        } else if embedded || reduced() {
            tabs.jump(page);
        } else if tabs.target != page {
            tabs.head_for(page, now);
            if tabs.left.is_some() {
                let generation = tabs.generation;
                cx.spawn(async move |hero, cx| {
                    cx.background_executor().timer(HOLD).await;
                    let _ = hero.update(cx, |hero, cx| {
                        if hero.tab_change.generation == generation
                            && hero.tab_change.left.take().is_some()
                        {
                            cx.notify();
                        }
                    });
                })
                .detach();
            }
        }
        let (shown, moving) = self.tab_change.at(ready, now);
        if moving {
            window.request_motion_frame();
        }
        // What was held goes once it is out of sight or the new rows stand in.
        let gone = shown.page != Page::Trajectory && self.tab_change.target != Page::Trajectory;
        let replaced = shown.page == Page::Trajectory && !shown.leaving && self.trajectory_laid();
        if gone || replaced || self.tab_change.change.is_none() {
            self.tab_change.left = None;
        }
        shown
    }

    /// The Trajectory page, if `shown` is it: toolbar, timeline and ledger
    /// below the conversation header.
    pub(super) fn trajectory_page(
        &self,
        shown: &Shown,
        window: &Window,
        cx: &App,
    ) -> Option<AnyElement> {
        if shown.page != Page::Trajectory {
            return None;
        }
        let live = self.trajectory_entity();
        let held = self.tab_change.left.as_ref();
        let view = match held {
            Some(held) if shown.leaving || !self.trajectory_laid() => Some(held),
            _ => live,
        }?
        .clone();
        let place = view.read(cx).ledger_place();
        // The first picture of a page has no sizes to go by, so the second is
        // built too. After that a moving page is only painted elsewhere.
        let stamp = super::stamp((view.entity_id(), shown.opacity > 0.0));
        let kept = self.tab_change.change.is_some() && window.keeps("trajectory-page", stamp);
        let content = (!kept).then(|| view.into_any_element());
        let mut page = shown.moved(
            div()
                .debug_selector(|| "trajectory-seat".into())
                .flex_1()
                .min_h_0()
                .w_full()
                .child(gpui::kept("trajectory-page", stamp, content)),
        );
        if shown.veil > 0.0 {
            let color = cx.theme().palette.alias_bg_layer_1;
            page.veil = Some((
                place,
                Rgba {
                    a: color.a * shown.veil,
                    ..color
                },
            ));
        }
        Some(page.into_any_element())
    }
}

/// An element painted at another place and opacity. Its layout stays.
pub(super) struct Moved {
    child: AnyElement,
    opacity: f32,
    shift: f32,
    blocks: bool,
    veil: Option<(Rc<Cell<Bounds<Pixels>>>, Rgba)>,
}

impl Moved {
    /// `blocks` keeps clicks from what is below, for a page on its way out.
    pub(super) fn new(element: impl IntoElement, opacity: f32, shift: f32, blocks: bool) -> Self {
        Self {
            child: element.into_any_element(),
            opacity,
            shift,
            blocks,
            veil: None,
        }
    }
}

impl IntoElement for Moved {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for Moved {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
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
        bounds: Bounds<Pixels>,
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.prepaint(window, cx);
        if self.blocks {
            window.insert_hitbox(bounds, HitboxBehavior::BlockMouse);
        }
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
        let motion = PaintMotion {
            shift: point(px(self.shift), px(0.0)),
            opacity: self.opacity,
            ..PaintMotion::default()
        };
        let child = &mut self.child;
        let veil = self.veil.take();
        let paint = |window: &mut Window| {
            window.with_paint_motion(motion, |window| {
                child.paint(window, cx);
                if let Some((place, color)) = veil {
                    window.paint_quad(fill(place.get(), color));
                }
            });
        };
        // A page to the side of its place stays inside it.
        if self.shift == 0.0 {
            paint(window);
        } else {
            window.with_content_mask(Some(ContentMask { bounds }), paint);
        }
    }
}

#[derive(Default)]
struct LineState {
    tab: String,
    from: String,
    since: Option<Instant>,
    /// Offset from the new place, and width, that the glide starts with.
    start: Option<(f32, f32)>,
    /// Where the line was painted last, and how wide.
    at: Option<(f32, f32)>,
}

/// The line under the tabs, which glides to the chosen one.
#[derive(Clone, Default)]
pub(super) struct Line(Rc<RefCell<LineState>>);

impl Line {
    /// `tab` is the chosen one now.
    pub(super) fn select(&self, tab: &str) {
        let mut line = self.0.borrow_mut();
        if line.tab == tab {
            return;
        }
        line.from = std::mem::replace(&mut line.tab, tab.to_owned());
        line.start = None;
        line.since = (!line.from.is_empty() && !reduced()).then(gpui::frame_now);
    }

    /// The next choice is shown without a glide.
    fn forget(&self) {
        *self.0.borrow_mut() = LineState::default();
    }

    /// The colour of the name of `tab`.
    pub(super) fn color(&self, tab: &str, chosen: bool, lit: Rgba, unlit: Rgba) -> Rgba {
        let (to, from) = if chosen { (lit, unlit) } else { (unlit, lit) };
        let line = self.0.borrow();
        let Some(started) = line.since.filter(|_| chosen || line.from == tab) else {
            return to;
        };
        let t = super::switching::ease(since(started, gpui::frame_now()) / TINT);
        let mix = |a: f32, b: f32| a + (b - a) * t;
        Rgba {
            r: mix(from.r, to.r),
            g: mix(from.g, to.g),
            b: mix(from.b, to.b),
            a: mix(from.a, to.a),
        }
    }

    /// Where the line is painted, for the chosen tab's place `x` and width `w`.
    /// `true` while it is on its way.
    fn place(&self, x: f32, w: f32, now: Instant) -> ((f32, f32), bool) {
        let mut line = self.0.borrow_mut();
        let mut shown = (x, w);
        if let Some(started) = line.since {
            let passed = since(started, now);
            let start = line
                .start
                .or_else(|| line.at.map(|(at, width)| (at - x, width)));
            match start {
                Some((offset, width)) if passed < GLIDE => {
                    let t = curve(passed / GLIDE);
                    shown = (x + offset * (1.0 - t), width + (w - width) * t);
                    line.start = start;
                }
                _ => line.since = None,
            }
        }
        line.at = Some(shown);
        (shown, line.since.is_some())
    }

    /// Where the line was painted last, and how wide.
    #[cfg(test)]
    pub(super) fn painted(&self) -> Option<(f32, f32)> {
        self.0.borrow().at
    }

    /// The line, to sit in the chosen tab.
    pub(super) fn under(&self, color: Rgba) -> impl IntoElement + use<> {
        let line = self.clone();
        canvas(
            |_, _, _| (),
            move |bounds: Bounds<Pixels>, (), window, _| {
                let now = gpui::frame_now();
                let ((x, width), gliding) = line.place(
                    f32::from(bounds.origin.x),
                    f32::from(bounds.size.width),
                    now,
                );
                let place = Bounds::new(
                    point(px(x), bounds.origin.y),
                    size(px(width), bounds.size.height),
                );
                window.paint_quad(fill(place, color).corner_radii(px(2.0)));
                if gliding {
                    window.request_motion_frame();
                }
            },
        )
        .size_full()
    }
}

#[cfg(test)]
mod tests;
