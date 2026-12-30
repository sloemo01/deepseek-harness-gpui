//! Parts of a frame that the next frame can show again, at another place.
//!
//! A frame that only moves things, such as a scroll or a panel that slides in,
//! draws most of the window as it was. A kept part leaves what it painted, its
//! hitboxes and its listeners in the rendered frame, and a still frame copies
//! them, shifted, in place of building the part's elements again.

use crate::{
    AnyElement, AnyView, App, Bounds, ContentMask, Element, ElementId, EntityId, GlobalElementId, Hitbox,
    HitboxBehavior, InspectorElementId, Instant, IntoElement, LayoutId, PaintIndex, Pixels, Point, PrepaintStateIndex,
    SharedString, Size, Style, Window, point, px, relative, scene::PaintScale, size,
};
use std::{
    any::TypeId,
    cell::{Cell, RefCell},
    ops::Range,
    rc::Rc,
    time::Duration,
};

/// How far beyond its element a [`Kept`] paints, for shadows.
const AROUND: Pixels = px(64.);

/// Whether what a kept part shows is out of date.
#[derive(Default)]
#[doc(hidden)]
pub struct Stale {
    part: Cell<bool>,
    /// The part around it, which holds a copy of it.
    around: RefCell<Option<Rc<Stale>>>,
}

impl Stale {
    fn mark(&self) {
        self.part.set(true);
        if let Some(around) = &*self.around.borrow() {
            around.mark();
        }
    }
}

/// What one element left in the rendered frame.
#[derive(Clone)]
#[doc(hidden)]
pub struct KeptPart {
    /// The frame that holds the ranges.
    frame: usize,
    /// Tells apart what the element was built from, where a still frame can
    /// change it.
    stamp: u64,
    /// Where the element was laid out.
    origin: Point<Pixels>,
    size: Size<Pixels>,
    /// What of it was painted, whether or not it was in sight.
    reach: Bounds<Pixels>,
    /// How far from `origin` this frame shows it, in whole device pixels.
    shift: Point<Pixels>,
    clip: Bounds<Pixels>,
    /// As inserted, without the clip.
    hitboxes: Rc<[Hitbox]>,
    prepaint: Range<PrepaintStateIndex>,
    paint: Range<PaintIndex>,
    /// Whether something in it called [`Window::needs_every_frame`].
    fresh: bool,
    /// How far it can move down, against the top of what is in sight, without
    /// anything in it moving inside it.
    play: Range<Pixels>,
    /// The top of what was in sight as it was built.
    top: Pixels,
    /// The moment it was built for.
    built: Instant,
    /// The element states that only its layout used, before `prepaint`.
    layout_states: LayoutStates,
    stale: Rc<Stale>,
}

/// The keys of the element states that a layout used.
#[doc(hidden)]
pub type LayoutStates = Rc<[(GlobalElementId, TypeId)]>;

/// How long still frames can show a part again.
const LONGEST_KEPT: Duration = Duration::from_millis(500);

/// No limit to how far a part can move.
pub(crate) const FREE: Range<Pixels> = px(f32::NEG_INFINITY)..px(f32::INFINITY);

impl KeptPart {
    pub(crate) fn mark_stale(&self) {
        self.stale.mark();
    }

    /// Have it built for the next frame.
    pub(crate) fn set_fresh(&mut self) {
        self.fresh = true;
    }

    /// Keep the element states of a layout that came before the prepaint.
    pub(crate) fn set_layout_states(&mut self, states: LayoutStates) {
        self.layout_states = states;
    }

    pub(crate) fn size(&self) -> Size<Pixels> {
        self.size
    }

    pub(crate) fn stamp(&self) -> u64 {
        self.stamp
    }

    pub(crate) fn is_of(&self, frame: usize) -> bool {
        self.frame == frame
    }
}

/// The kept owner of an element when it painted, for its input callbacks.
pub struct MotionScope {
    view: EntityId,
    part: Option<Rc<Stale>>,
}

impl MotionScope {
    /// Redraw the captured owner without invalidating unrelated kept parts.
    pub fn invalidate(&self, window: &Window) {
        window.changed_in(self.part.as_ref(), self.view);
    }
}

impl Window {
    /// Capture the current element's owner during paint for a later scroll or
    /// drag callback. Do not retain this beyond the life of the painted drawing.
    pub fn motion_scope(&self) -> MotionScope {
        self.invalidator.debug_assert_paint_or_prepaint();
        MotionScope { view: self.current_view(), part: self.painted_part() }
    }

    /// Whether nothing changed since the last frame but the place of things.
    /// What [`kept`] and a list with [`crate::List::keep_items`] hold is then
    /// shown again as it was.
    pub fn still(&self) -> bool {
        self.still
    }

    /// Like [`Self::request_animation_frame`], for a motion that changes nothing
    /// inside a kept part. The next frame is still unless something else
    /// changes too. A paint finisher, which belongs to no view, can call it.
    pub fn request_motion_frame(&self) {
        self.invalidator.debug_assert_paint_or_prepaint();
        let root = || self.root.as_ref().map(AnyView::entity_id);
        let Some(view) = self.rendered_entity_stack.last().copied().or_else(root) else { return };
        self.on_next_frame(move |window, _| window.moved(view));
    }

    /// Run `act`, whose notifications change nothing inside a kept part but what
    /// its stamp or its size tells.
    pub fn only_moves<R>(&mut self, act: impl FnOnce(&mut Self) -> R) -> R {
        let before = self.invalidator.set_only_moves(true);
        let result = act(self);
        self.invalidator.set_only_moves(before);
        result
    }

    /// [`Self::only_moves`] for a pressed pointer that drags a divider. Only the
    /// divider listens to it, so its next move does not have the window drawn
    /// in full first.
    pub fn only_drags<R>(&mut self, act: impl FnOnce(&mut Self) -> R) -> R {
        self.drag_moves = true;
        self.only_moves(act)
    }

    /// Like [`Self::request_animation_frame`], for a motion that only the element
    /// being drawn shows. The next frame builds the kept part around it and
    /// shows the others again.
    pub fn request_frame_here(&self) {
        self.needs_every_frame();
        self.request_motion_frame();
    }

    /// Run `act`, which reads what elements note down as they paint, such as the
    /// texts a selection can start in. A part shown again notes nothing, so the
    /// window is drawn in full first if it shows one.
    pub fn with_all_painted(&mut self, cx: &mut App, act: impl FnOnce(&mut Self, &mut App) + 'static) {
        if !self.shown_again {
            return act(self, cx);
        }
        self.defer(cx, |window, cx| {
            window.refresh();
            window.draw(cx).clear();
            act(window, cx);
        });
    }

    /// The kept part whose element is being painted, for [`Self::changed_in`].
    pub(crate) fn painted_part(&self) -> Option<Rc<Stale>> {
        self.painted_part.clone()
    }

    /// Draw `view` again, in which something changed that only `part` shows.
    pub(crate) fn changed_in(&self, part: Option<&Rc<Stale>>, view: EntityId) {
        if let Some(part) = part {
            part.mark();
        }
        self.moved(view);
    }

    /// Have the kept parts around the element that is being drawn built for each
    /// frame. For what a frame has to do itself, such as placing a native view.
    pub fn needs_every_frame(&self) {
        self.invalidator.debug_assert_paint_or_prepaint();
        self.fresh_marks.set(self.fresh_marks.get() + 1);
    }

    /// How often [`Self::needs_every_frame`] was called. It differs before and
    /// after building an element that needs every frame; see [`Kept::fresh`].
    pub fn fresh_marks(&self) -> usize {
        self.fresh_marks.get()
    }

    /// What of the content mask is in sight. An element inside a kept part can
    /// have a larger mask, for what a later frame brings into sight.
    pub fn sight(&self) -> Bounds<Pixels> {
        let mask = self.content_mask().bounds;
        self.sight.map_or(mask, |sight| mask.intersect(&sight))
    }

    /// How far down in `row` a header of `height` has to be to stay in sight
    /// while any of the row is. A kept part around it is built again once a
    /// movement changes that.
    pub fn pin_to_top(&self, row: Bounds<Pixels>, height: Pixels) -> Pixels {
        self.invalidator.debug_assert_prepaint();
        let most = (row.size.height - height).max(px(0.));
        let hidden = self.sight().top() - row.top();
        let down = hidden.clamp(px(0.), most);
        let play = self.play.take();
        let start = if hidden <= px(0.) { hidden } else if hidden >= most { FREE.start } else { px(0.) };
        let end = if hidden <= px(0.) { FREE.end } else if hidden >= most { hidden - most } else { px(0.) };
        self.play.set(play.start.max(start)..play.end.min(end));
        down
    }

    /// A hitbox for a native view, which each frame has to place.
    pub fn insert_native_hitbox(&mut self, bounds: Bounds<Pixels>) -> Hitbox {
        self.needs_every_frame();
        self.insert_hitbox(bounds, HitboxBehavior::Normal)
    }

    /// Prepaint an element at `origin` with `prepaint`, so that the next still
    /// frame can show it again. `reach` is how much of it to paint; `clip`
    /// how much of that is in sight.
    pub(crate) fn prepaint_kept(
        &mut self,
        stamp: u64,
        bounds: Bounds<Pixels>,
        reach: Bounds<Pixels>,
        prepaint: impl FnOnce(&mut Self),
    ) -> KeptPart {
        let clip = self.content_mask().bounds;
        let marks = self.fresh_marks();
        let start = self.prepaint_index();
        let around = (self.sight.replace(self.sight()), self.play.replace(FREE));
        let top = self.sight().top();
        self.content_mask_stack.push(ContentMask { bounds: reach });
        prepaint(self);
        self.content_mask_stack.pop();
        self.sight = around.0;
        let play = self.play.replace(around.1);
        self.play.set(self.narrowed(&play));
        let end = self.prepaint_index();
        let inserted = &mut self.next_frame.hitboxes[start.hitboxes_index..end.hitboxes_index];
        let hitboxes: Rc<[Hitbox]> = inserted.iter().cloned().collect();
        for hitbox in inserted {
            hitbox.content_mask.bounds = hitbox.content_mask.bounds.intersect(&clip);
        }
        KeptPart {
            frame: self.frame,
            stamp,
            origin: bounds.origin,
            size: bounds.size,
            reach,
            shift: Point::default(),
            clip,
            hitboxes,
            prepaint: start..end,
            paint: PaintIndex::default()..PaintIndex::default(),
            fresh: self.fresh_marks() != marks,
            play,
            top,
            built: crate::frame_now(),
            layout_states: Rc::default(),
            stale: Rc::default(),
        }
    }

    /// Run `layout` and return the element states it used too, for a part that is
    /// laid out before [`Self::prepaint_kept`].
    pub(crate) fn noting_states<R>(&mut self, layout: impl FnOnce(&mut Self) -> R) -> (R, LayoutStates) {
        let start = self.prepaint_index();
        let result = layout(self);
        (result, self.next_frame.element_states_since(&start))
    }

    /// Paint the element of `part` with `paint`.
    pub(crate) fn paint_kept(&mut self, part: &mut KeptPart, paint: impl FnOnce(&mut Self)) {
        self.with_kept_scale(part.shift, part.clip, |window| {
            window.content_mask_stack.push(ContentMask { bounds: part.reach });
            let marks = window.fresh_marks();
            part.stale.around.replace(window.painted_part.clone());
            let around = window.painted_part.replace(part.stale.clone());
            let start = window.paint_index();
            paint(window);
            window.painted_part = around;
            part.paint = start..window.paint_index();
            part.fresh |= window.fresh_marks() != marks;
            window.content_mask_stack.pop();
        });
    }

    /// Whether this frame can show `part` again. A deferred element or a text
    /// field inside it has to be built for each frame.
    pub(crate) fn shows_again(&self, part: &KeptPart) -> bool {
        let deferred = part.prepaint.start.deferred_draws_index != part.prepaint.end.deferred_draws_index;
        let typing = part.paint.start.input_handlers_index != part.paint.end.input_handlers_index;
        let current = !part.fresh && !part.stale.part.get();
        let again = self.still && part.frame + 1 == self.frame && current && !deferred && !typing;
        again && !self.renews(part)
    }

    /// Whether this frame builds `part` again because it is old. One part in each
    /// frame is, so that nothing in a part stays out of date during a long motion
    /// and no frame has to build them all.
    fn renews(&self, part: &KeptPart) -> bool {
        let old = crate::frame_now().saturating_duration_since(part.built) >= LONGEST_KEPT;
        old && self.renews_part.replace(false)
    }

    /// Prepaint `part` as it was, at `origin`. Returns `None` when more of it
    /// comes into sight than was painted.
    pub(crate) fn prepaint_again(
        &mut self,
        part: &KeptPart,
        origin: Point<Pixels>,
    ) -> Option<KeptPart> {
        let device = self.scale_factor();
        let whole = |length: Pixels| px((f32::from(length) * device).round() / device);
        let moved = origin - part.origin;
        let shift = point(whole(moved.x), whole(moved.y));
        let clip = self.content_mask().bounds;
        let seen = clip.intersect(&Bounds::new(part.origin + shift, part.size));
        let seen = Bounds::new(seen.origin - shift, seen.size);
        if !seen.is_empty() && seen.intersect(&part.reach) != seen {
            return None;
        }
        let down = shift.y - (self.sight().top() - part.top);
        if down < part.play.start || down > part.play.end {
            return None;
        }
        self.play.set(self.narrowed(&part.play));

        // Keep the layout states before the prepaint range, just as when the
        // element was built. Otherwise each replay adds them to that range again.
        self.next_frame.use_element_states(&part.layout_states);
        let start = self.prepaint_index();
        self.next_frame.hitboxes.extend(part.hitboxes.iter().map(|hitbox| {
            let mask = hitbox.content_mask.bounds;
            Hitbox {
                bounds: Bounds::new(hitbox.bounds.origin + shift, hitbox.bounds.size),
                content_mask: ContentMask {
                    bounds: Bounds::new(mask.origin + shift, mask.size).intersect(&clip),
                },
                ..hitbox.clone()
            }
        }));
        self.reuse_prepaint_without_hitboxes(part.prepaint.clone());
        self.shown_moved |= shift != Point::default();
        self.shown_again = true;
        Some(KeptPart {
            frame: self.frame,
            shift,
            clip,
            prepaint: start..self.prepaint_index(),
            ..part.clone()
        })
    }

    /// Paint `part`, which [`Self::prepaint_again`] returned, as it was.
    pub(crate) fn paint_again(&mut self, part: &mut KeptPart) {
        let controls: Vec<_> = self
            .rendered_frame
            .window_control_hitboxes
            .iter()
            .filter_map(|(area, control)| {
                let own = part.hitboxes.iter().find(|hitbox| hitbox.id == control.id)?;
                let bounds = Bounds::new(own.bounds.origin + part.shift, own.bounds.size);
                Some((*area, Hitbox { bounds, ..own.clone() }))
            })
            .collect();
        self.next_frame.window_control_hitboxes.extend(controls);
        part.stale.around.replace(self.painted_part.clone());
        self.with_kept_scale(part.shift, part.clip, |window| {
            let start = window.paint_index();
            window.reuse_paint(part.paint.clone());
            part.paint = start..window.paint_index();
        });
    }

    /// How far the part being built can move when a part inside it has `play`.
    fn narrowed(&self, play: &Range<Pixels>) -> Range<Pixels> {
        let own = self.play.replace(FREE);
        own.start.max(play.start)..own.end.min(play.end)
    }

    fn with_kept_scale(
        &mut self,
        shift: Point<Pixels>,
        clip: Bounds<Pixels>,
        paint: impl FnOnce(&mut Self),
    ) {
        let device = self.scale_factor();
        // Painted in full, so that a later frame can fade it differently.
        let opacity = std::mem::replace(&mut self.element_opacity, 1.0);
        self.next_frame.scene.push_paint_scale(PaintScale {
            center: Point::default(),
            factor: 1.0,
            shift: shift.scale(device),
            opacity,
            clip: clip.scale(device),
        });
        paint(self);
        self.next_frame.scene.pop_paint_scale();
        self.element_opacity = opacity;
    }

    /// Whether this frame can show the part `id` again, built from what `stamp`
    /// says. [`kept`] then needs no element for it.
    pub fn keeps(&self, id: &'static str, stamp: u64) -> bool {
        let part = self.kept_parts.get(id);
        part.is_some_and(|part| part.stamp == stamp && self.shows_again(part))
    }
}

/// An element that fills its parent and that a still frame shows again.
///
/// Build `child` unless [`Window::keeps`] says that this frame can do without.
/// `id` is unique in the window. The part lays out as a root of its own.
pub fn kept(id: &'static str, stamp: u64, child: Option<AnyElement>) -> Kept {
    Kept { id, stamp, child, fresh: false }
}

impl Kept {
    /// Whether the next frame has to build the child too, because what built it
    /// called [`Window::needs_every_frame`].
    pub fn fresh(mut self, fresh: bool) -> Self {
        self.fresh = fresh;
        self
    }
}

/// See [`kept`].
pub struct Kept {
    id: &'static str,
    stamp: u64,
    child: Option<AnyElement>,
    fresh: bool,
}

impl IntoElement for Kept {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for Kept {
    type RequestLayoutState = ();
    type PrepaintState = Option<KeptPart>;

    fn id(&self) -> Option<ElementId> {
        Some(ElementId::Name(SharedString::new_static(self.id)))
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
        let mut style = Style::default();
        style.size = size(relative(1.).into(), relative(1.).into());
        (window.request_layout(style, None, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Option<KeptPart> {
        if let Some(child) = &mut self.child {
            let reach = bounds.dilate(AROUND);
            let mut part = window.prepaint_kept(self.stamp, bounds, reach, |window| {
                child.layout_as_root(bounds.size.into(), window, cx);
                child.prepaint_at(bounds.origin, window, cx);
            });
            part.fresh |= self.fresh;
            return Some(part);
        }
        let part = window.kept_parts.get(self.id).filter(|part| part.size == bounds.size).cloned();
        let part = part.and_then(|part| window.prepaint_again(&part, bounds.origin));
        window.kept_missed |= part.is_none();
        part
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        (): &mut (),
        part: &mut Option<KeptPart>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(mut part) = part.take() else {
            return;
        };
        match &mut self.child {
            Some(child) => window.paint_kept(&mut part, |window| child.paint(window, cx)),
            None => window.paint_again(&mut part),
        }
        window.kept_parts.insert(self.id, part);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        self as gpui, Context, Hsla, InteractiveElement, ListAlignment, ListState, ParentElement,
        Render, ScaledPixels, ScrollDelta, ScrollWheelEvent, StatefulInteractiveElement, Styled,
        TestAppContext, WindowControlArea, div,
        hsla, list, scene::Quad,
    };
    use std::cell::Cell;

    fn color(row: usize) -> Hsla {
        hsla(row as f32 / 40., 0.8, 0.5, 1.)
    }

    /// A panel at the left that slides, and a list whose rows are centered in
    /// what the panel leaves.
    struct Room {
        rows: ListState,
        panel: Pixels,
        built: Rc<Cell<usize>>,
        clicks: Rc<Cell<usize>>,
        panels: usize,
        /// How much is added to the third row.
        taller: Pixels,
    }

    impl Render for Room {
        fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let built = self.built.clone();
            let panel = (!window.keeps("panel", 1)).then(|| {
                self.panels += 1;
                let button = div().id("button").size(px(20.)).ml(px(5.)).bg(color(39)).hover(|button| button.bg(color(37)));
                let button = button.window_control_area(WindowControlArea::Close).on_click(|_, _, _| {});
                div().size_full().bg(color(38)).child(button).into_any_element()
            });
            let taller = self.taller;
            let clicks = self.clicks.clone();
            let rows = list(self.rows.clone(), move |ix, _, _| {
                let clicks = clicks.clone();
                built.set(built.get() + 1);
                let row = div().id(ix).w(px(100.)).h(px(30. + ix as f32) + if ix == 2 { taller } else { px(0.) }).bg(color(ix)).hover(|row| row.bg(color(37)));
                div().w_full().flex().justify_center().child(row.active(|row| row.bg(color(36))).on_click(move |_, _, _| clicks.set(clicks.get() + 1))).into_any_element()
            });
            div()
                .flex()
                .size_full()
                .child(
                    div().w(self.panel).h_full().overflow_hidden().child(
                        div().w(px(100.)).ml(self.panel - px(100.)).h_full().child(kept("panel", 1, panel)),
                    ),
                )
                .child(div().flex_1().h_full().child(rows.keep_items(7).size_full()))
        }
    }

    /// What of each quad can be seen, and what of each hitbox can be reached.
    fn seen(window: &Window) -> (Vec<(Quad, Bounds<ScaledPixels>)>, Vec<(Bounds<Pixels>, Bounds<Pixels>)>, usize) {
        let frame = &window.rendered_frame;
        let quads = frame.scene.quads.iter().map(|quad| {
            let seen = quad.bounds.intersect(&quad.content_mask.bounds);
            (quad.clone(), seen)
        });
        let hits = frame.hitboxes.iter().map(|hitbox| {
            (hitbox.bounds, hitbox.bounds.intersect(&hitbox.content_mask.bounds))
        });
        let hits = hits.filter(|(_, reached)| !reached.is_empty());
        (quads.collect(), hits.collect(), frame.window_control_hitboxes.len())
    }

    fn same_as_in_full(window: &mut Window, cx: &mut App) {
        let shown = seen(window);
        window.refresh();
        window.draw(cx).clear();
        assert!(!window.still());
        let full = seen(window);
        assert_eq!(shown.0.len(), full.0.len());
        for (shown, full) in shown.0.iter().zip(&full.0) {
            assert_eq!(shown.1, full.1);
            assert_eq!(shown.0.bounds, full.0.bounds);
            assert_eq!(shown.0.background, full.0.background);
        }
        assert_eq!(shown.1, full.1);
        assert_eq!(shown.2, full.2);
    }

    fn room(cx: &mut TestAppContext) -> (crate::Entity<Room>, &mut crate::VisualTestContext) {
        cx.add_window_view(|_, _| Room {
            rows: ListState::new(40, ListAlignment::Top, px(50.)),
            panel: px(100.),
            built: Rc::default(),
            clicks: Rc::default(),
            panels: 0,
            taller: px(0.),
        })
    }

    fn wheel(window: &mut Window, down: f32, cx: &mut App) {
        let delta = ScrollDelta::Pixels(point(px(0.), px(-down)));
        let event = ScrollWheelEvent { position: point(px(300.), px(100.)), delta, ..Default::default() };
        window.dispatch_event(crate::PlatformInput::ScrollWheel(event), cx);
        window.draw(cx).clear();
    }

    #[crate::test]
    fn a_scroll_shows_the_rows_again(cx: &mut TestAppContext) {
        let (room, cx) = room(cx);
        cx.update(|window, cx| {
            window.draw(cx).clear();
            room.read(cx).built.take();
            for down in [7., 11., 40., -13., 200., -180.] {
                wheel(window, down, cx);
                assert!(window.still());
                assert!(!room.read(cx).built.take().gt(&12));
                wheel(window, 1., cx);
                assert!(window.still());
                // The one that this pixel brings into sight.
                assert!(room.read(cx).built.take() <= 1, "after {down}");
                same_as_in_full(window, cx);
                room.read(cx).built.take();
            }
        });
    }

    #[crate::test]
    fn a_slide_shows_the_rows_and_the_panel_again(cx: &mut TestAppContext) {
        let (room, cx) = room(cx);
        cx.update(|window, cx| {
            window.draw(cx).clear();
            room.read(cx).built.take();
            let panels = room.read(cx).panels;
            for width in [80., 44., 10., 0., 30., 100.] {
                room.update(cx, |room, _| room.panel = px(width));
                window.moved(room.entity_id());
                window.draw(cx).clear();
                assert!(window.still());
                assert_eq!(room.read(cx).built.take(), 0);
                assert_eq!(room.read(cx).panels, panels);
            }
            let panels = room.read(cx).panels;
            room.update(cx, |room, _| room.panel = px(60.));
            window.moved(room.entity_id());
            window.draw(cx).clear();
            assert_eq!(room.read(cx).panels, panels);
            same_as_in_full(window, cx);
        });
    }

    #[crate::test]
    fn a_list_at_its_end_shows_the_rows_again(cx: &mut TestAppContext) {
        let (room, cx) = room(cx);
        cx.update(|window, cx| {
            let end = crate::ListOffset { item_ix: 40, offset_in_item: px(0.) };
            for width in [100., 60., 20.] {
                room.update(cx, |room, _| {
                    room.rows.scroll_to(end);
                    room.panel = px(width);
                });
                window.moved(room.entity_id());
                window.draw(cx).clear();
                let built = room.read(cx).built.take();
                assert_eq!(built == 0, width < 100., "{built} at {width}");
            }
            let before = room.read(cx).rows.logical_scroll_top();
            assert!(before.item_ix < 39);
            same_as_in_full(window, cx);
        });
    }

    #[crate::test]
    fn a_native_view_is_drawn_in_every_frame(cx: &mut TestAppContext) {
        struct Native(Rc<Cell<usize>>);

        impl Render for Native {
            fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let drawn = self.0.clone();
                let view = crate::canvas(
                    |bounds, window, _| window.insert_native_hitbox(bounds),
                    move |_, _, _, _| drawn.set(drawn.get() + 1),
                );
                let native = (!window.keeps("native", 0)).then(|| view.size_full().into_any_element());
                div().size_full().child(kept("native", 0, native))
            }
        }

        let (native, cx) = cx.add_window_view(|_, _| Native(Rc::default()));
        cx.update(|window, cx| {
            window.draw(cx).clear();
            native.read(cx).0.take();
            for frame in 1..4 {
                window.moved(native.entity_id());
                window.draw(cx).clear();
                assert!(window.still());
                assert_eq!(native.read(cx).0.get(), frame);
            }
        });
    }

    #[crate::test]
    fn a_motion_in_a_row_has_only_that_row_built(cx: &mut TestAppContext) {
        struct Rows {
            list: ListState,
            built: Rc<Cell<[usize; 4]>>,
            fade: f32,
        }

        impl Render for Rows {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let built = self.built.clone();
                let row = move |ix: usize, window: &mut Window, _: &mut App| {
                    let mut all = built.get();
                    all[ix] += 1;
                    built.set(all);
                    if ix == 2 {
                        window.request_frame_here();
                    }
                    div().h(px(20.)).w_full().bg(color(ix)).into_any_element()
                };
                let rows = list(self.list.clone(), row).keep_items(1).size_full();
                div().size_full().opacity(self.fade).child(rows)
            }
        }

        let (rows, cx) = cx.add_window_view(|_, _| Rows {
            list: ListState::new(4, ListAlignment::Top, px(0.)),
            built: Rc::default(),
            fade: 0.25,
        });
        cx.update(|window, cx| {
            window.draw(cx).clear();
            rows.read(cx).built.take();
            for (frame, fade) in [(1, 0.5), (2, 1.)] {
                rows.update(cx, |rows, _| rows.fade = fade);
                window.moved(rows.entity_id());
                window.draw(cx).clear();
                assert_eq!(rows.read(cx).built.get(), [0, 0, frame, 0]);
                let quads = &window.rendered_frame.scene.quads;
                let alphas: Vec<_> = quads.iter().filter_map(|quad| Some(quad.background.as_solid()?.a)).collect();
                assert_eq!(alphas, [fade; 4]);
            }
        });
    }

    /// A list inside a part.
    struct Nest(ListState, Rc<Cell<usize>>);

    impl Render for Nest {
        fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let part = (!window.keeps("nest", 1)).then(|| {
                let built = self.1.clone();
                let rows = list(self.0.clone(), move |ix, _, _| {
                    built.set(built.get() + 1);
                    div().id(ix).w_full().h(px(40.)).bg(color(ix)).hover(|row| row.bg(color(37))).into_any_element()
                });
                rows.keep_items(1).size_full().into_any_element()
            });
            div().size_full().child(kept("nest", 1, part))
        }
    }

    fn point_at(window: &mut Window, cx: &mut App, position: Point<Pixels>) {
        let event = crate::MouseMoveEvent { position, ..Default::default() };
        window.dispatch_event(crate::PlatformInput::MouseMove(event), cx);
        window.draw(cx).clear();
    }

    #[crate::test]
    fn a_pointer_over_rows_has_only_those_rows_built(cx: &mut TestAppContext) {
        let (room, cx) = room(cx);
        cx.update(|window, cx| {
            window.draw(cx).clear();
            room.read(cx).built.take();
            let panels = room.read(cx).panels;
            let middle = 100. + (f32::from(window.viewport_size().width) - 100.) / 2.;
            for (y, rows) in [(10., 1), (40., 2), (45., 0), (80., 2)] {
                point_at(window, cx, point(px(middle), px(y)));
                assert_eq!(room.read(cx).built.take(), rows, "at {y}");
                assert_eq!(room.read(cx).panels, panels);
            }
            same_as_in_full(window, cx);
            room.read(cx).built.take();
            let panels = room.read(cx).panels;
            point_at(window, cx, point(px(10.), px(10.)));
            assert_eq!(room.read(cx).built.take(), 1, "the row that the pointer left");
            assert_eq!(room.read(cx).panels, panels + 1);
            same_as_in_full(window, cx);
        });
    }

    #[crate::test]
    fn a_press_in_a_row_has_only_that_row_built(cx: &mut TestAppContext) {
        let (room, cx) = room(cx);
        cx.update(|window, cx| {
            window.draw(cx).clear();
            let middle = 100. + (f32::from(window.viewport_size().width) - 100.) / 2.;
            let position = point(px(middle), px(100.));
            point_at(window, cx, position);
            window.draw(cx).clear();
            let (button, click_count) = (crate::MouseButton::Left, 1);
            let down = crate::MouseDownEvent { button, position, click_count, ..Default::default() };
            let up = crate::MouseUpEvent { button, position, click_count, ..Default::default() };
            for (event, clicks) in [(crate::PlatformInput::MouseDown(down), 0), (crate::PlatformInput::MouseUp(up), 1)] {
                room.read(cx).built.take();
                window.dispatch_event(event, cx);
                assert_eq!(room.read(cx).clicks.get(), clicks);
                window.draw(cx).clear();
                assert!(window.still());
                assert_eq!(room.read(cx).built.take(), 1);
                let pressed = window.rendered_frame.scene.quads.iter().any(|quad| quad.background == color(36).into());
                assert_eq!(pressed, clicks == 0);
                same_as_in_full(window, cx);
            }
        });
    }

    #[crate::test]
    fn a_pointer_over_a_row_inside_a_part_shows_there(cx: &mut TestAppContext) {
        let rows = ListState::new(40, ListAlignment::Top, px(50.));
        let (nest, cx) = cx.add_window_view(|_, _| Nest(rows, Rc::default()));
        cx.update(|window, cx| {
            window.draw(cx).clear();
            nest.read(cx).1.take();
            // The pointer starts over the first row.
            for (y, built) in [(10., 0), (60., 2), (70., 0), (130., 2)] {
                point_at(window, cx, point(px(20.), px(y)));
                assert_eq!(nest.read(cx).1.take(), built, "at {y}");
                same_as_in_full(window, cx);
                nest.read(cx).1.take();
            }
        });
    }

    #[crate::test]
    fn a_row_that_grows_alone_is_built(cx: &mut TestAppContext) {
        let (room, cx) = room(cx);
        cx.update(|window, cx| {
            window.draw(cx).clear();
            room.read(cx).built.take();
            let panels = room.read(cx).panels;
            for taller in [10., 25.] {
                room.update(cx, |room, _| {
                    room.taller = px(taller);
                    room.rows.remeasure(2..3);
                });
                window.moved(room.entity_id());
                window.draw(cx).clear();
                assert_eq!(room.read(cx).built.take(), 1);
                assert_eq!(room.read(cx).panels, panels);
                let rows = window.rendered_frame.scene.quads.iter();
                let third = rows.clone().find(|quad| quad.background.as_solid() == Some(color(2))).unwrap();
                assert_eq!(third.bounds.size.height, px(32. + taller).scale(window.scale_factor()));
            }
            same_as_in_full(window, cx);
        });
    }

    /// Rows with a live element, which paints as many squares as the cell says,
    /// before the list, in its second row and after it.
    struct Growing(ListState, Rc<Cell<usize>>, Rc<Cell<usize>>);

    fn squares(count: Rc<Cell<usize>>) -> impl IntoElement {
        let squares = |count: usize, origin: Point<Pixels>, window: &mut Window| {
            for ix in 0..count {
                let at = origin + point(px(12. * ix as f32), px(0.));
                window.paint_quad(crate::fill(Bounds::new(at, size(px(10.), px(10.))), color(ix)));
            }
        };
        let paint = move |bounds: Bounds<Pixels>, (), window: &mut Window, _: &mut App| {
            let shown = count.clone();
            let again = move |now, window: &mut Window, _: &mut App| {
                squares(shown.get(), bounds.origin, window);
                Some(now)
            };
            let now = std::time::Instant::now();
            window.paint_live(now, |window| squares(count.get(), bounds.origin, window), Rc::new(again));
        };
        crate::canvas(|_, _, _| (), paint).w_full().h(px(10.))
    }

    impl Render for Growing {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let (count, built) = (self.1.clone(), self.2.clone());
            let rows = list(self.0.clone(), move |ix, _, _| {
                built.set(built.get() + 1);
                let row = div().w_full().h(px(40.)).bg(color(ix));
                let row = if ix == 1 { row.child(squares(count.clone())) } else { row };
                row.into_any_element()
            });
            let rows = rows.keep_items(1).w_full().flex_1();
            let edge = || squares(self.1.clone());
            div().size_full().flex().flex_col().child(edge()).child(rows).child(edge())
        }
    }

    /// A still frame shows what a live paint left, and the next live paint starts
    /// from that, for as many rounds as `counts` says.
    #[crate::test]
    fn a_live_element_that_grows_leaves_the_rows(cx: &mut TestAppContext) {
        let rows = ListState::new(40, ListAlignment::Top, px(50.));
        let (view, cx) = cx.add_window_view(|_, _| Growing(rows, Rc::new(Cell::new(1)), Rc::default()));
        cx.update(|window, cx| {
            let id = view.entity_id();
            for counts in [&[3][..], &[0], &[3, 0], &[0, 4, 1], &[2, 2, 5, 0, 1, 3], &[5, 1, 0, 0, 4]] {
                for ends_live in [false, true] {
                    window.refresh();
                    window.draw(cx).clear();
                    for count in counts {
                        view.read(cx).1.set(*count);
                        view.read(cx).2.take();
                        window.draw_live_paints(cx).clear();
                        window.draw_live_paints(cx).clear();
                        view.read(cx).0.scroll_by(px(1.));
                        window.moved(id);
                        window.draw(cx).clear();
                        assert!(window.still());
                        // Only what the scroll brings into sight.
                        assert!(view.read(cx).2.get() <= 2, "{counts:?}");
                    }
                    if ends_live {
                        view.read(cx).1.set(counts.len());
                        window.draw_live_paints(cx).clear();
                    }
                    same_as_in_full(window, cx);
                    view.read(cx).0.scroll_by(px(-(counts.len() as f32)));
                }
            }
        });
    }

    /// Rows that count how often they are built, one of them with a spinner.
    struct Spins(ListState, Rc<Cell<usize>>);

    impl Render for Spins {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let built = self.1.clone();
            let rows = list(self.0.clone(), move |ix, _, _| {
                built.set(built.get() + 1);
                let row = div().w_full().h(px(40.));
                let turn = std::time::Duration::from_secs(10);
                let spinner = || crate::live("spinner", turn, |at| div().size(px(10.)).bg(hsla(at, 1., 0.5, 1.)));
                if ix == 1 { row.child(spinner()) } else { row.bg(color(ix)) }.into_any_element()
            });
            div().size_full().flex().child(rows.keep_items(1).size_full())
        }
    }

    #[crate::test]
    fn a_spinner_in_a_row_shown_again_goes_on(cx: &mut TestAppContext) {
        let rows = ListState::new(6, ListAlignment::Top, px(0.));
        let (view, cx) = cx.add_window_view(|_, _| Spins(rows, Rc::default()));
        cx.update(|window, cx| {
            window.draw(cx).clear();
            let start = Instant::now();
            let looks = |window: &Window| seen(window).0.iter().map(|(quad, _)| quad.background).collect::<Vec<_>>();
            for (frame, moves) in [0., 3., -2.].into_iter().enumerate() {
                let before = looks(window);
                view.read(cx).1.take();
                view.read(cx).0.scroll_by(px(moves));
                window.moved(view.entity_id());
                crate::in_frame(Some(start + Duration::from_millis(14 * (frame as u64 + 1))), || {
                    window.draw(cx).clear();
                    assert!(window.still());
                    assert_eq!(view.read(cx).1.get(), 0, "no row is built");
                    let after = looks(window);
                    let changed = before.iter().zip(&after).filter(|(before, after)| before != after).count();
                    assert_eq!((before.len(), changed), (after.len(), 1), "only the spinner");
                    // At its new place and in the looks of this moment.
                    same_as_in_full(window, cx);
                });
            }
        });
    }

    /// A part with a spinner and a selectable label that repeats beside a square that moves.
    struct Runs(Rc<Cell<f32>>, Rc<Cell<usize>>, crate::TextSelection);

    impl Render for Runs {
        fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let turn = Duration::from_secs(10);
            let built = self.1.clone();
            let part = (!window.keeps("runs", 1)).then(|| {
                built.set(built.get() + 1);
                let spinner = crate::live("spinner", turn, |at| div().size(px(10.)).bg(hsla(at, 1., 0.5, 1.)));
                div().size(px(100.)).child(spinner).into_any_element()
            });
            self.2.begin_frame(color(3));
            let label = |at: f32| div().text_color(hsla(at, 1., 0.5, 1.)).child(crate::StyledText::new("Running"));
            let square = div().ml(px(self.0.get())).size(px(20.)).bg(color(2));
            div()
                .size_full()
                .child(div().size(px(100.)).child(kept("runs", 1, part)))
                .child(crate::selectable_row(&self.2, 0, crate::live("label", turn, label)))
                .child(square)
        }
    }

    #[crate::test]
    fn a_spinner_in_a_kept_part_goes_on_beside_a_running_label(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, _| Runs(Rc::default(), Rc::default(), Default::default()));
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear();
            view.read(cx).2.press(point(px(1.), px(101.)), 3, false);
            view.read(cx).2.release();
            window.refresh();
            window.draw(cx).clear();
            assert_eq!(view.read(cx).2.text().as_deref(), Some("Running"));
            let start = Instant::now();
            let spinner = |window: &Window| window.rendered_frame.scene.quads[0].background;
            for frame in 1..4_u8 {
                let before = spinner(window);
                view.read(cx).1.take();
                view.read(cx).0.set(f32::from(frame));
                window.moved(view.entity_id());
                crate::in_frame(Some(start + Duration::from_millis(14 * u64::from(frame))), || {
                    let texts = window.selection_paints;
                    window.draw(cx).clear();
                    assert!(window.still());
                    assert_eq!(view.read(cx).1.get(), 0, "the part is shown again");
                    assert_ne!(spinner(window), before);
                    assert_eq!(window.selection_paints, texts + 1, "the label is painted once");
                    same_as_in_full(window, cx);
                });
            }
        });
    }

    #[crate::test]
    fn a_long_motion_builds_old_parts_one_by_one(cx: &mut TestAppContext) {
        let (room, cx) = room(cx);
        cx.update(|window, cx| {
            window.refresh();
            room.read(cx).built.take();
            window.draw(cx).clear();
            let parts = room.read(cx).built.take() + 1;
            let mut panels = room.read(cx).panels;
            let mut renewed = 0;
            std::thread::sleep(LONGEST_KEPT);
            for _ in 0..parts + 3 {
                window.moved(room.entity_id());
                window.draw(cx).clear();
                assert!(window.still());
                let built = room.read(cx).built.take() + room.read(cx).panels - panels;
                panels = room.read(cx).panels;
                assert!(built <= 1, "{built}");
                renewed += built;
            }
            assert_eq!(renewed, parts);
            same_as_in_full(window, cx);
        });
    }

    #[crate::test]
    fn a_dragged_divider_shows_the_rows_again(cx: &mut TestAppContext) {
        let (room, cx) = room(cx);
        let moves = |window: &mut Window, cx: &mut App, x: f32| {
            let event = crate::MouseMoveEvent {
                position: point(px(x), px(5.)),
                pressed_button: Some(crate::MouseButton::Left),
                ..Default::default()
            };
            window.dispatch_event(crate::PlatformInput::MouseMove(event), cx);
        };
        cx.update(|window, cx| {
            window.draw(cx).clear();
            // The press draws the window in full.
            moves(window, cx, 100.);
            room.read(cx).built.take();
            for width in [90., 70., 50.] {
                moves(window, cx, width);
                window.only_drags(|_| room.update(cx, |room, cx| {
                    room.panel = px(width);
                    cx.notify();
                }));
                window.draw(cx).clear();
                assert_eq!(room.read(cx).built.take(), 0, "at {width}");
            }
            same_as_in_full(window, cx);
        });
    }

    #[crate::test]
    fn a_change_has_everything_built(cx: &mut TestAppContext) {
        let (room, cx) = room(cx);
        cx.update(|window, cx| {
            window.draw(cx).clear();
            room.read(cx).built.take();
            window.moved(room.entity_id());
            room.update(cx, |_, cx| cx.notify());
            window.draw(cx).clear();
            assert!(!window.still());
            assert!(room.read(cx).built.take() > 5);
        });
    }

    #[crate::test]
    fn a_press_after_a_scroll_finds_what_is_there(cx: &mut TestAppContext) {
        let (room, cx) = room(cx);
        cx.update(|window, cx| {
            window.draw(cx).clear();
            wheel(window, 25., cx);
            assert!(window.still());
            let down = crate::MouseDownEvent { position: point(px(300.), px(100.)), ..Default::default() };
            window.dispatch_event(crate::PlatformInput::MouseDown(down), cx);
            assert!(!window.still());
            assert!(room.read(cx).built.take() > 5);
        });
    }

    #[crate::test]
    fn what_reads_the_painted_rows_finds_those_shown_again(cx: &mut TestAppContext) {
        let (room, cx) = room(cx);
        let found = Rc::new(Cell::new(None));
        let read = |window: &mut Window, cx: &mut App| {
            let (found, built) = (found.clone(), room.read(cx).built.clone());
            built.take();
            window.with_all_painted(cx, move |window, _| found.set(Some((window.still(), built.take() > 5))));
        };
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear();
            read(window, cx);
            assert_eq!(found.take(), Some((false, false)), "already painted");
            window.only_moves(|_| room.update(cx, |_, cx| cx.notify()));
            window.draw(cx).clear();
            assert!(window.still());
            assert!(window.moved_at.is_none());
            read(window, cx);
        });
        assert_eq!(found.take(), Some((false, true)), "painted first");
    }

    #[crate::test]
    fn a_pressed_pointer_finds_what_moved_by_itself(cx: &mut TestAppContext) {
        let (room, cx) = room(cx);
        let pressed = |window: &mut Window, cx: &mut App| {
            let event = crate::MouseMoveEvent {
                position: point(px(300.), px(100.)),
                pressed_button: Some(crate::MouseButton::Left),
                ..Default::default()
            };
            window.dispatch_event(crate::PlatformInput::MouseMove(event), cx);
        };
        cx.update(|window, cx| {
            window.draw(cx).clear();
            pressed(window, cx);
            room.read(cx).rows.scroll_by(px(25.));
            window.only_moves(|_| room.update(cx, |_, cx| cx.notify()));
            window.draw(cx).clear();
            assert!(window.still());
            pressed(window, cx);
            assert!(!window.still());
        });
    }

    /// Rows whose first 10px stay in sight while any of the row is, as the
    /// header of an open section does.
    struct Pinned(ListState, Rc<Cell<usize>>, Pixels);

    impl Render for Pinned {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let clicks = self.1.clone();
            let last = self.2;
            let rows = list(self.0.clone(), move |ix, _, _| {
                let clicks = clicks.clone();
                let header = move || {
                    let clicks = clicks.clone();
                    div().id(ix).w(px(100.)).h(px(10.)).bg(color(ix)).on_click(move |_, _, _| clicks.set(clicks.get() + 1))
                };
                let pin = crate::canvas(
                    move |bounds, window, cx| {
                        let down = window.pin_to_top(bounds, px(10.));
                        let mut element = header().into_any_element();
                        element.layout_as_root(size(px(100.).into(), px(10.).into()), window, cx);
                        element.prepaint_at(bounds.origin + point(px(0.), down), window, cx);
                        element
                    },
                    |_, mut element, window, cx| element.paint(window, cx),
                );
                let height = if ix == 5 { px(400.) + last } else { px(100.) };
                div().w_full().h(height).child(pin.size_full()).into_any_element()
            });
            div().size_full().flex().flex_col().child(div().h(px(40.))).child(rows.keep_items(1).w_full().flex_1())
        }
    }

    fn pinned(cx: &mut TestAppContext) -> (crate::Entity<Pinned>, &mut crate::VisualTestContext) {
        let rows = ListState::new(40, ListAlignment::Top, px(50.));
        cx.add_window_view(|_, _| Pinned(rows, Rc::default(), px(0.)))
    }

    #[crate::test]
    fn a_pinned_header_stays_at_the_top_in_a_still_frame(cx: &mut TestAppContext) {
        let (view, cx) = pinned(cx);
        cx.update(|window, cx| {
            window.draw(cx).clear();
            for down in [30., 25., 40., 60., 200., 170., 250., 40., -30., -300., -90., -7.] {
                view.read(cx).0.scroll_by(px(down));
                window.moved(view.entity_id());
                window.draw(cx).clear();
                assert!(window.still(), "after {down}");
                same_as_in_full(window, cx);
                // The second one can show the rows of a still frame again.
                for more in [3., 5.] {
                    view.read(cx).0.scroll_by(px(more));
                    window.moved(view.entity_id());
                    window.draw(cx).clear();
                    assert!(window.still(), "after {down}");
                }
                same_as_in_full(window, cx);
            }
        });
    }

    #[crate::test]
    fn a_pinned_header_takes_a_click_while_its_row_grows(cx: &mut TestAppContext) {
        let (view, cx) = pinned(cx);
        cx.update(|window, cx| {
            window.draw(cx).clear();
            view.read(cx).0.scroll_to(crate::ListOffset { item_ix: 5, offset_in_item: px(100.) });
            window.refresh();
            window.draw(cx).clear();
            let header = |window: &Window| {
                let color = Some(color(5));
                let quads = window.rendered_frame.scene.quads.iter();
                let mut headers = quads.filter(|quad| quad.background.as_solid() == color);
                headers.next().map(|quad| quad.bounds.origin.y)
            };
            let top = Some(px(40.).scale(window.scale_factor()));
            assert_eq!(header(window), top);
            let grow = |window: &mut Window, cx: &mut App| {
                view.update(cx, |view, _| {
                    view.2 += px(12.);
                    view.0.remeasure(5..6);
                    view.0.scroll_by(px(12.));
                });
                window.moved(view.entity_id());
                window.draw(cx).clear();
                assert!(window.still());
                assert_eq!(header(window), top);
            };
            grow(window, cx);
            let (button, position, click_count) = (crate::MouseButton::Left, point(px(20.), px(45.)), 1);
            point_at(window, cx, position);
            let down = crate::MouseDownEvent { button, position, click_count, ..Default::default() };
            let up = crate::MouseUpEvent { button, position, click_count, ..Default::default() };
            window.dispatch_event(crate::PlatformInput::MouseDown(down), cx);
            grow(window, cx);
            grow(window, cx);
            window.dispatch_event(crate::PlatformInput::MouseUp(up), cx);
            assert_eq!(view.read(cx).1.get(), 1);
        });
    }

    #[crate::test]
    fn a_window_at_rest_is_drawn_in_full(cx: &mut TestAppContext) {
        let (_, cx) = room(cx);
        cx.update(|window, cx| {
            window.draw(cx).clear();
            wheel(window, 25., cx);
            assert!(window.moved_at.is_some());
        });
        cx.executor().advance_clock(std::time::Duration::from_millis(500));
        std::thread::sleep(std::time::Duration::from_millis(120));
        cx.executor().advance_clock(std::time::Duration::from_millis(500));
        cx.run_until_parked();
        cx.update(|window, cx| {
            if window.moved_at.is_some() {
                window.draw(cx).clear();
            }
            assert!(!window.still());
            assert!(window.moved_at.is_none());
        });
    }
}
