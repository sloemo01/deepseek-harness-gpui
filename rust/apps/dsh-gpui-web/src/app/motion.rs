//! Motion of the page: surfaces over it, values that follow a spring, and toasts.

use std::time::Duration;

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

thread_local! {
    /// Widths that the items of [`row_item`] take at rest.
    static WIDTHS: std::cell::RefCell<std::collections::HashMap<SharedString, Pixels>> =
        std::cell::RefCell::default();
}

/// An item of a row with a `gap` between its items. It makes room for itself when
/// it comes and gives the room back when it goes; `item` is drawn until then.
pub(super) fn row_item(key: SharedString, shown: bool, gap: f32, shrinks: bool, item: AnyElement) -> AnyElement {
    let name = key.clone();
    sprung(key, if shown { 1.0 } else { 0.0 }, 0.34, move |t| {
        let width = WIDTHS.with_borrow(|widths| widths.get(&name).copied());
        let seat = div()
            .flex()
            .map(|seat| if shrinks { seat.min_w_0() } else { seat.flex_none() })
            .on_children_prepainted(move |bounds, _, _| {
                if let Some(bounds) = bounds.first() {
                    WIDTHS.with_borrow_mut(|widths| widths.insert(name.clone(), bounds.size.width));
                }
            });
        if t >= 1.0 {
            return seat.child(item).into_any_element();
        }
        seat.overflow_hidden()
            .ml(px(-gap * (1.0 - t)))
            .w(width.unwrap_or_default() * t)
            .opacity(t * t)
            .when(t > 0.0, |seat| seat.child(div().flex().flex_none().child(item)))
            .into_any_element()
    })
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
    sprung(key, if shown { 1.0 } else { 0.0 }, 0.34, move |t| {
        div()
            .flex_none()
            .flex()
            .items_center()
            .justify_end()
            .overflow_hidden()
            // An absent mark takes back the gap the row puts before it.
            .ml(px(-gap * (1.0 - t)))
            .w(px(size * t))
            .h(px(size))
            .opacity(t * t)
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
    })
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

thread_local! {
    /// Last drawn state of each disclosure mark and when it last flipped.
    static FLIPS: std::cell::RefCell<std::collections::HashMap<String, (bool, f64)>> =
        std::cell::RefCell::default();
}

/// Whether `key` flipped to `open` within the last `ms`. A mark drawn for the
/// first time has not flipped, so scrolling a row into view never animates it.
fn flipping(key: &str, open: bool, ms: u64) -> bool {
    let now = crate::platform::date_now();
    FLIPS.with_borrow_mut(|flips| {
        let (was, at) = flips.entry(key.to_owned()).or_insert((open, 0.0));
        if *was != open {
            (*was, *at) = (open, now);
        }
        now - *at < ms as f64
    }) && !reduced()
}

/// CSS `ease`.
pub(super) const EASE: (f32, f32, f32, f32) = (0.25, 0.1, 0.25, 1.0);
/// CSS `ease-in-out`.
pub(super) const EASE_IN_OUT: (f32, f32, f32, f32) = (0.42, 0.0, 0.58, 1.0);

/// `element` with an opacity transition of `ms` whenever `shown` changes.
pub(super) fn fading<E: IntoElement + Styled + 'static>(
    key: &str,
    shown: bool,
    ms: u64,
    curve: (f32, f32, f32, f32),
    element: E,
) -> AnyElement {
    let rest = if shown { 1.0 } else { 0.0 };
    if !flipping(&format!("{key}:fade"), shown, ms) {
        return element.opacity(rest).into_any_element();
    }
    element
        .with_animation(
            SharedString::from(format!("{key}:fade:{shown}")),
            Animation::new(Duration::from_millis(ms)),
            move |element, t| {
                let t = cubic_bezier(curve, t);
                element.opacity(if shown { t } else { 1.0 - t })
            },
        )
        .into_any_element()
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
        let changed = AREA.with_borrow_mut(|area| {
            let ours = area.as_ref() == Some(&key);
            if ours != *hovering {
                *area = hovering.then(|| key.clone());
            }
            ours != *hovering
        });
        if changed {
            window.refresh();
        }
    }
}

/// `draw(turn)` with `turn` running 0 to 1 as the disclosure opens, over a CSS
/// `ease` transition of `ms`.
fn turning(
    key: &str,
    open: bool,
    ms: u64,
    draw: impl Fn(f32) -> AnyElement + 'static,
) -> AnyElement {
    let rest = if open { 1.0 } else { 0.0 };
    if !flipping(key, open, ms) {
        return draw(rest);
    }
    div()
        .with_animation(
            SharedString::from(format!("{key}:turn:{open}")),
            Animation::new(Duration::from_millis(ms)),
            move |seat, t| {
                let t = cubic_bezier(EASE, t);
                seat.child(draw(if open { t } else { 1.0 - t }))
            },
        )
        .into_any_element()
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
