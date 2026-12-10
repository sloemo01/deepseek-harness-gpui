//! Oracle enter motion for overlays (`MenuSurface`, `Modal`, `Toast`).
//!
//! Animations key on an id that changes whenever the overlay opens anew, so
//! a reopened overlay replays its enter motion.

use std::time::Duration;

use dsh_client_ui_core::layout::metrics::motion::cubic_bezier;
use dsh_client_ui_primitives::units::u131a::MENU_TRANSITION_MS;
use gpui::{
    Animation, AnimationExt, AnyElement, App, ElementId, Hsla, IntoElement, ParentElement,
    PathBuilder, SharedString, Styled, Transformation, Window, canvas, div, point, px, radians,
    svg,
};

/// `--ds-transition-duration` with `--ds-ease-in-out`: dialogs fade in.
const MODAL_ENTER: Duration = Duration::from_millis(200);
/// `dsh-toast-in`: 160 ms ease-out, sliding 6 px down.
const TOAST_ENTER: Duration = Duration::from_millis(160);
pub(super) const TOAST_FADE_MS: u64 = 1_000;

fn ease_out(t: f32) -> f32 {
    cubic_bezier((0.0, 0.0, 0.58, 1.0), t)
}

pub(super) fn menu_exit_opacity(t: f32) -> f32 {
    1.0 - cubic_bezier((0.42, 0.0, 1.0, 1.0), t)
}

fn ease_in_out(t: f32) -> f32 {
    dsh_client_ui_core::layout::metrics::motion::ease_in_out(t)
}

pub(super) fn reduced() -> bool {
    crate::platform::reduced_motion()
}

/// Spring a menu surface in: opacity plus a small rise on opencode's
/// critically damped snappy curve (duration 0.3s, bounce 0 — the same spring
/// feel as its composer), since GPUI transformations only exist on svg.
pub(super) fn menu_enter<E: IntoElement + Styled + 'static>(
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

/// Fade a dialog (and its mask) in.
pub(super) fn modal_enter<E: IntoElement + Styled + 'static>(
    id: impl Into<ElementId>,
    element: E,
) -> AnyElement {
    if reduced() {
        return element.into_any_element();
    }
    element
        .with_animation(
            id,
            Animation::new(MODAL_ENTER).with_easing(ease_in_out),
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

/// Whether the pointer is over the area that reports to [`track_area`].
pub(super) fn over_area(key: &str) -> bool {
    AREA.with_borrow(|area| area.as_ref().is_some_and(|area| area.as_ref() == key))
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

/// The retry row's mark: the right and bottom 1.5px borders around a 6px square,
/// turned from pointing right to pointing down when the row opens.
pub(super) fn retry_mark(key: &str, open: bool, color: impl Into<Hsla>) -> AnyElement {
    let color = color.into();
    turning(key, open, 120, move |turn| {
        let angle = (-45.0 + 90.0 * turn).to_radians();
        canvas(
            |_, _, _| (),
            move |bounds, (), window, _| {
                let at = |x: f32, y: f32| {
                    bounds.center()
                        + point(
                            px(x * angle.cos() - y * angle.sin()),
                            px(x * angle.sin() + y * angle.cos()),
                        )
                };
                let mut mark = PathBuilder::stroke(px(1.5));
                mark.move_to(at(3.0, -3.75));
                mark.line_to(at(3.0, 3.0));
                mark.line_to(at(-3.75, 3.0));
                if let Ok(mark) = mark.build() {
                    window.paint_path(mark, color);
                }
            },
        )
        .flex_none()
        .size(px(7.5))
        .into_any_element()
    })
}
