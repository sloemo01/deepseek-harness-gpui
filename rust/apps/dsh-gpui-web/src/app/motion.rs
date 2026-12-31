//! Motion of the page: surfaces over it, values that follow a spring, and toasts.

use std::{cell::Cell, rc::Rc, time::Duration};

use dsh_client_ui_core::{layout::metrics::motion::cubic_bezier, spring::Spring};
use dsh_ui_prelude::{FluentBuilder, surface::{From, surface}};
use gpui::{
    Animation, AnimationExt, AnyElement, App, Bounds, Element, ElementId, GlobalElementId, Hsla,
    InspectorElementId, IntoElement, LayoutId, ParentElement, PathBuilder, Pixels, SharedString,
    Styled, Transformation, Window, canvas, div, point, px, radians, svg,
};

/// `dsh-toast-in`: 160 ms ease-out, sliding 6 px down.
const TOAST_ENTER: Duration = Duration::from_millis(160);
pub(super) const TOAST_FADE_MS: u64 = 1_000;

fn ease_out(t: f32) -> f32 {
    cubic_bezier((0.0, 0.0, 0.58, 1.0), t)
}

pub(super) fn reduced() -> bool {
    crate::platform::reduced_motion()
}

/// `element` as the open menu `key`: it springs out of the pointer, and back into
/// the same place once it is no longer drawn.
pub(super) fn menu(key: impl Into<SharedString>, element: impl IntoElement) -> AnyElement {
    surface(key, From::Pointer, element).into_any_element()
}

/// `element` as the open dialog `key`: it grows from its center and shrinks back.
pub(super) fn dialog(key: impl Into<SharedString>, element: impl IntoElement) -> AnyElement {
    surface(key, From::Center, element).into_any_element()
}

/// `element` as the mask `key`, which fades in and out.
pub(super) fn mask(key: impl Into<SharedString>, element: impl IntoElement) -> AnyElement {
    surface(key, From::Fade, element).into_any_element()
}

thread_local! {
    /// Springs of the values that [`sprung`] draws.
    static SPRINGS: std::cell::RefCell<std::collections::HashMap<SharedString, Spring>> =
        std::cell::RefCell::default();
}

/// `draw(value)` with `value` following `target` on a spring that takes about
/// `seconds`. A change on the way turns the motion around from where it is; a
/// value drawn for the first time starts at its target. It asks for frames only
/// while it moves.
pub(super) fn sprung(
    key: impl Into<SharedString>,
    target: f32,
    seconds: f32,
    draw: impl FnOnce(f32) -> AnyElement + 'static,
) -> AnyElement {
    Sprung { key: key.into(), target, seconds, draw: Some(Box::new(draw)) }.into_any_element()
}

/// Draw the value under `key` at its target next time.
pub(super) fn forget(key: &str) {
    SPRINGS.with_borrow_mut(|springs| springs.remove(key));
}

/// Let the value under `key` start at `value` unless it has one, and take about
/// `seconds` from there.
pub(super) fn begin(key: SharedString, value: f32, seconds: f32) {
    SPRINGS.with_borrow_mut(|springs| {
        springs.entry(key).or_insert_with(|| Spring::from_duration(value, seconds, 0.0));
    });
}

/// An item of a row with a `gap` between its items. It makes room for itself when
/// it comes and gives the room back when it goes; `item` is drawn until then.
pub(super) fn row_item(key: SharedString, shown: bool, gap: f32, shrinks: bool, item: AnyElement) -> AnyElement {
    stateful(format!("{key}:width").into(), move |width: Option<Rc<Cell<Pixels>>>, _| {
        let width = width.unwrap_or_default();
        let measured = width.clone();
        let row = sprung(key, if shown { 1.0 } else { 0.0 }, 0.34, move |t| {
            let width = measured.get();
            let seat = div()
                .flex()
                .map(|seat| if shrinks { seat.min_w_0() } else { seat.flex_none() })
                .on_children_prepainted(move |bounds, _, _| {
                    if shown && let Some(bounds) = bounds.first() {
                        measured.set(bounds.size.width);
                    }
                });
            if t >= 1.0 {
                return seat.child(item).into_any_element();
            }
            if t <= 0.0 {
                return div().hidden().into_any_element();
            }
            coming(seat, f32::from(width) * t, gap, t, shrinks)
                .child(div().flex().flex_none().child(item))
                .into_any_element()
        });
        (row, width)
    })
}

/// Whether the item under `key` is out of its row, or never was in it.
pub(super) fn is_gone(key: &str) -> bool {
    SPRINGS.with_borrow(|springs| springs.get(key).is_none_or(|spring| spring.value() <= 0.0 && spring.target() <= 0.0))
}

/// [`row_item`] for a text of this `width`, which its row can cut short.
pub(super) fn row_text(key: SharedString, shown: bool, width: f32, gap: f32, text: AnyElement) -> AnyElement {
    sprung(key, if shown { 1.0 } else { 0.0 }, 0.34, move |t| {
        if t >= 1.0 {
            return text;
        }
        if t <= 0.0 {
            return div().hidden().into_any_element();
        }
        coming(div().flex(), width * t, gap, t, true)
            .child(div().flex().flex_none().child(text))
            .into_any_element()
    })
}

/// Reserve the visible width and take back the unused share of the row's gap.
/// Taffy mismeasures negative margins on zero-width or non-shrinking items
/// when the containing row sizes to its content.
fn coming(seat: gpui::Div, width: f32, gap: f32, t: f32, shrinks: bool) -> gpui::Div {
    let width = px(width.max(1.0));
    seat.overflow_hidden()
        .flex_shrink()
        .when(!shrinks, |seat| seat.min_w(width))
        .ml(px(-gap * (1.0 - t)))
        .w(width)
        .opacity(t * t)
}

/// The value under `key` now, and whether it is still on its way.
fn advance(key: &SharedString, target: f32, seconds: f32) -> (f32, bool) {
    SPRINGS.with_borrow_mut(|springs| {
        let spring = springs
            .entry(key.clone())
            .or_insert_with(|| Spring::from_duration(target, seconds, 0.0));
        if reduced() {
            spring.snap(target);
            return (target, false);
        }
        spring.set_target(target);
        let moving = spring.tick();
        (spring.value(), moving)
    })
}

struct Sprung {
    key: SharedString,
    target: f32,
    seconds: f32,
    draw: Option<Box<dyn FnOnce(f32) -> AnyElement>>,
}

impl IntoElement for Sprung {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl Element for Sprung {
    type RequestLayoutState = AnyElement;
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
    ) -> (LayoutId, AnyElement) {
        let (value, moving) = advance(&self.key, self.target, self.seconds);
        if moving {
            window.request_frame_here();
        }
        let draw = self.draw.take().expect("an element is laid out once");
        let mut element = draw(value);
        (element.request_layout(window, cx), element)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        element: &mut AnyElement,
        window: &mut Window,
        cx: &mut App,
    ) {
        element.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        element: &mut AnyElement,
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        element.paint(window, cx);
    }
}

/// A `size` wide mark that makes room for itself in a row with a `gap` between
/// its items, and gives the room back when it goes.
pub(super) fn row_mark(
    key: &'static str,
    shown: bool,
    size: f32,
    gap: f32,
    mark: gpui::Svg,
) -> AnyElement {
    sprung(key, if shown { 1.0 } else { 0.0 }, 0.34, move |t| mark_at(t, size, gap, mark))
}

/// The mark of [`row_mark`], `t` of the way in.
fn mark_at(t: f32, size: f32, gap: f32, mark: gpui::Svg) -> AnyElement {
    if t <= 0.0 {
        return div().hidden().into_any_element();
    }
    let seat = div().flex_none().flex().items_center().justify_end().h(px(size));
    coming(seat, size * t, gap, t, false)
        .child(
            div()
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .size(px(size))
                .child(mark.size(px(size * (0.5 + 0.5 * t)))),
        )
        .into_any_element()
}

/// Opacity half of the message-send spring; the rise rides on the composer's
/// own layout, not a with_animation margin — gpui animations repaint rather
/// than re-layout in anchored and shrink-wrapped seats, so the translation
/// half lives in the transcript's manual motion pass.
pub(super) fn message_enter<E: IntoElement + Styled + 'static>(
    id: impl Into<ElementId>,
    element: E,
) -> AnyElement {
    if reduced() {
        return element.into_any_element();
    }
    let duration = Duration::from_millis(300);
    element
        .with_animation(
            id,
            Animation::new(duration).with_easing(dsh_client_ui_core::spring::spring_easing(duration)),
            |el, t| el.opacity(t),
        )
        .into_any_element()
}

/// Slide a toast in, hold it, then fade it out.
pub(super) fn toast_motion<E: IntoElement + Styled + 'static>(
    id: impl Into<ElementId>,
    element: E,
    hold_ms: u64,
) -> AnyElement {
    let reduced = reduced();
    let total_ms = hold_ms + TOAST_FADE_MS;
    let enter = TOAST_ENTER.as_millis() as f32;
    let fade_from = hold_ms as f32;
    element
        .with_animation(
            id,
            Animation::new(Duration::from_millis(total_ms)),
            move |el, t| {
                let now = t * total_ms as f32;
                let entered = if reduced { 1.0 } else { ease_out(now / enter) };
                let fade = if now <= fade_from {
                    1.0
                } else {
                    1.0 - cubic_bezier(
                        (0.25, 0.1, 0.25, 1.0),
                        (now - fade_from) / TOAST_FADE_MS as f32,
                    )
                };
                el.mt(gpui::px(-6.0 * (1.0 - entered)))
                    .opacity(entered.min(fade))
            },
        )
        .into_any_element()
}

/// CSS `ease`.
pub(super) const EASE: (f32, f32, f32, f32) = (0.25, 0.1, 0.25, 1.0);
/// CSS `ease-in-out`.
pub(super) const EASE_IN_OUT: (f32, f32, f32, f32) = (0.42, 0.0, 0.58, 1.0);

/// State follows the painted row, including when GPUI replays a kept paint.
struct StatefulMotion<S, F> {
    key: SharedString,
    draw: Option<F>,
    state: std::marker::PhantomData<S>,
}

fn stateful<S: 'static>(
    key: SharedString,
    draw: impl FnOnce(Option<S>, &mut Window) -> (AnyElement, S) + 'static,
) -> AnyElement {
    StatefulMotion::<S, _> { key, draw: Some(draw), state: std::marker::PhantomData }.into_any_element()
}

impl<S: 'static, F> IntoElement for StatefulMotion<S, F>
where
    F: FnOnce(Option<S>, &mut Window) -> (AnyElement, S) + 'static,
{
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl<S: 'static, F> Element for StatefulMotion<S, F>
where
    F: FnOnce(Option<S>, &mut Window) -> (AnyElement, S) + 'static,
{
    type RequestLayoutState = AnyElement;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(self.key.clone().into())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, AnyElement) {
        let draw = self.draw.take().expect("an element is laid out once");
        let mut element = window.with_element_state(id.unwrap(), draw);
        (element.request_layout(window, cx), element)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        element: &mut AnyElement,
        window: &mut Window,
        cx: &mut App,
    ) {
        element.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        element: &mut AnyElement,
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        element.paint(window, cx);
    }
}

struct FlipState {
    on: bool,
    changed: Option<gpui::Instant>,
}

fn flip(
    key: SharedString,
    on: bool,
    ms: u64,
    curve: (f32, f32, f32, f32),
    draw: impl FnOnce(f32) -> AnyElement + 'static,
) -> AnyElement {
    stateful(key, move |state: Option<FlipState>, window| {
        let now = gpui::frame_now();
        let mut state = state.unwrap_or(FlipState { on, changed: None });
        if state.on != on {
            state = FlipState { on, changed: Some(now) };
        }
        let elapsed = state.changed.map(|at| now.saturating_duration_since(at));
        let duration = Duration::from_millis(ms);
        let eased = match elapsed {
            Some(elapsed) if elapsed < duration && !reduced() => {
                window.request_frame_here();
                cubic_bezier(curve, elapsed.as_secs_f32() / duration.as_secs_f32())
            }
            _ => {
                state.changed = None;
                1.0
            }
        };
        (draw(if on { eased } else { 1.0 - eased }), state)
    })
}

/// `element` with an opacity transition of `ms` whenever `shown` changes.
pub(super) fn fading<E: IntoElement + Styled + 'static>(
    key: &str,
    shown: bool,
    ms: u64,
    curve: (f32, f32, f32, f32),
    element: E,
) -> AnyElement {
    flip(format!("{key}:fade").into(), shown, ms, curve, move |value| element.opacity(value).into_any_element())
}

thread_local! {
    /// The area under the pointer, among areas that don't overlap.
    static AREA: std::cell::RefCell<Option<SharedString>> = std::cell::RefCell::default();
}

/// Whether the pointer is over the area that reports to [`track_area`]. What
/// waits for that always shows to a finger.
pub(super) fn over_area(key: &str) -> bool {
    dsh_ui_prelude::touch::is() || AREA.with_borrow(|area| area.as_ref().is_some_and(|area| area.as_ref() == key))
}

/// Hover listener of an area whose content fades with the pointer.
pub(super) fn track_area(key: SharedString) -> impl Fn(&bool, &mut Window, &mut App) + 'static {
    move |hovering, window, _| {
        if set_area(&key, *hovering) {
            window.refresh();
        }
    }
}

/// Store hover for a caller using `on_hover_local`, which redraws its own part.
pub(super) fn track_local_area(key: SharedString) -> impl Fn(&bool, &mut Window, &mut App) + 'static {
    move |hovering, _, _| {
        set_area(&key, *hovering);
    }
}

fn set_area(key: &SharedString, hovering: bool) -> bool {
    AREA.with_borrow_mut(|area| {
        let ours = area.as_ref() == Some(key);
        if ours != hovering {
            *area = hovering.then(|| key.clone());
        }
        ours != hovering
    })
}

/// `draw(turn)` with `turn` running 0 to 1 as the disclosure opens, over a CSS
/// `ease` transition of `ms`.
fn turning(
    key: &str,
    open: bool,
    ms: u64,
    draw: impl Fn(f32) -> AnyElement + 'static,
) -> AnyElement {
    flip(format!("{key}:turn").into(), open, ms, EASE, draw)
}

/// Chevron that points down while its group is open and to the right while it
/// is closed, over an `ms` CSS `ease` transition.
pub(super) fn folding_chevron(
    key: &str,
    open: bool,
    ms: u64,
    size: f32,
    color: impl Into<Hsla>,
) -> AnyElement {
    let color = color.into();
    turning(key, open, ms, move |turn| {
        svg()
            .path(dsh_ui_prelude::icons::icon_asset_path(
                "chevron-down-outline",
                dsh_ui_prelude::IconWeight::Regular,
            ))
            .flex_none()
            .size(px(size))
            .text_color(color)
            .with_transformation(Transformation::rotate(radians(
                (turn - 1.0) * std::f32::consts::FRAC_PI_2,
            )))
            .into_any_element()
    })
}

/// Down chevron that turns half a circle over an `ms` CSS `ease` transition
/// when its disclosure opens.
pub(super) fn turning_chevron(
    key: &str,
    open: bool,
    ms: u64,
    size: f32,
    color: impl Into<Hsla>,
) -> AnyElement {
    let color = color.into();
    turning(key, open, ms, move |turn| {
        svg()
            .path(dsh_ui_prelude::icons::icon_asset_path(
                "chevron-down-outline",
                dsh_ui_prelude::IconWeight::Regular,
            ))
            .flex_none()
            .size(px(size))
            .text_color(color)
            .with_transformation(Transformation::rotate(radians(turn * std::f32::consts::PI)))
            .into_any_element()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::InteractiveElement as _;

    struct Disclosure(Option<bool>, Rc<Cell<f32>>);

    impl gpui::Render for Disclosure {
        fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
            let sampled = self.1.clone();
            div().children(self.0.map(|open| turning("row", open, 120, move |progress| {
                sampled.set(progress);
                div().into_any_element()
            })))
        }
    }

    #[gpui::test]
    fn reopening_an_unmounted_disclosure_does_not_animate_from_its_old_choice(cx: &mut gpui::TestAppContext) {
        let sampled = Rc::new(Cell::new(-1.0));
        let (view, cx) = cx.add_window_view(|_, _| Disclosure(Some(false), sampled.clone()));
        cx.update(|window, cx| { window.refresh(); window.draw(cx).clear(); });
        assert_eq!(sampled.get(), 0.0);

        view.update(cx, |view, cx| { view.0 = None; cx.notify(); });
        cx.update(|window, cx| { window.refresh(); window.draw(cx).clear(); });
        view.update(cx, |view, cx| { view.0 = Some(true); cx.notify(); });
        cx.update(|window, cx| { window.refresh(); window.draw(cx).clear(); });
        assert_eq!(sampled.get(), 1.0);
    }

    const MARKS: [f32; 3] = [13.0, 14.0, 14.0];

    struct Row {
        shown: [f32; 3],
        effort: f32,
    }

    impl gpui::Render for Row {
        fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
            let mut effort = div().debug_selector(|| "effort".into()).w(px(self.effort)).h(px(20.0));
            effort.style().flex_shrink = Some(1000.0);
            div().size_full().flex().items_start().child(
                div()
                    .debug_selector(|| "row".into())
                    .flex()
                    .min_w_0()
                    .gap(px(4.0))
                    .child(div().debug_selector(|| "name".into()).w(px(112.0)).h(px(20.0)))
                    .when(self.effort > 0.0, |row| row.child(effort))
                    .children(self.shown.into_iter().zip(MARKS).map(|(t, size)| mark_at(t, size, 4.0, svg())))
                    .child(div().flex_none().size(px(12.0))),
            )
        }
    }

    #[gpui::test]
    fn a_name_and_effort_keep_their_width_while_marks_slide(cx: &mut gpui::TestAppContext) {
        let (row, cx) = cx.add_window_view(|_, _| Row { shown: [0.0; 3], effort: 0.0 });
        let mut row_widths = Vec::new();
        for (ix, effort) in [(0, 48.0), (1, 0.0), (2, 32.0)] {
            for step in (0..=20).chain((0..20).rev()) {
                let t = step as f32 / 20.0;
                let mut shown = [0.0; 3];
                shown[ix] = t;
                row.update(cx, |row, cx| {
                    *row = Row { shown, effort };
                    cx.notify();
                });
                cx.run_until_parked();
                let mut width = |name| f32::from(cx.debug_bounds(name).unwrap().size.width);
                assert_eq!(width("name"), 112.0, "mark {ix} at {t} cuts off the name");
                if effort > 0.0 {
                    assert_eq!(width("effort"), effort, "mark {ix} at {t} cuts off the effort");
                }
                let mark = if t > 0.0 { (MARKS[ix] * t).max(1.0) + 4.0 * t } else { 0.0 };
                let want = 112.0 + 4.0 + 12.0 + mark + if effort > 0.0 { effort + 4.0 } else { 0.0 };
                row_widths.push((ix, t, width("row"), want));
            }
        }
        for (ix, t, got, want) in row_widths {
            assert!((got - want).abs() <= 1.0, "mark {ix} at {t}: row width {got}, expected {want}");
        }
    }
}
