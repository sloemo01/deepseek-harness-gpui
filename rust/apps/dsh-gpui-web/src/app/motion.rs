//! Oracle enter motion for overlays (`MenuSurface`, `Modal`, `Toast`).
//!
//! Animations key on an id that changes whenever the overlay opens anew, so
//! a reopened overlay replays its enter motion.

use std::time::Duration;

use gpui::{Animation, AnimationExt, AnyElement, ElementId, IntoElement, Styled};

/// `MENU_TRANSITION_MS.enter`: menus fade in over 40 ms, ease-out.
const MENU_ENTER: Duration = Duration::from_millis(40);
/// `--ds-transition-duration` with `--ds-ease-in-out`: dialogs fade in.
const MODAL_ENTER: Duration = Duration::from_millis(200);
/// `dsh-toast-in`: 160 ms ease-out, sliding 6 px down.
const TOAST_ENTER: Duration = Duration::from_millis(160);
/// `dsh-toast-fade`: the last second of a toast's hold fades it out.
const TOAST_FADE_MS: u64 = 1_000;

fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}

fn ease_in_out(t: f32) -> f32 {
    dsh_client_ui_core::layout::metrics::motion::ease_in_out(t)
}

pub(super) fn reduced() -> bool {
    web_sys::window()
        .and_then(|window| {
            window
                .match_media("(prefers-reduced-motion: reduce)")
                .ok()
                .flatten()
        })
        .is_some_and(|query| query.matches())
}

/// Fade a menu surface in.
pub(super) fn menu_enter<E: IntoElement + Styled + 'static>(
    id: impl Into<ElementId>,
    element: E,
) -> AnyElement {
    if reduced() {
        return element.into_any_element();
    }
    element
        .with_animation(
            id,
            Animation::new(MENU_ENTER).with_easing(ease_out),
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

/// Slide a toast in, hold it, then fade it during the final second of
/// `hold_ms`.
pub(super) fn toast_motion<E: IntoElement + Styled + 'static>(
    id: impl Into<ElementId>,
    element: E,
    hold_ms: u64,
) -> AnyElement {
    let reduced = reduced();
    let total = hold_ms.max(TOAST_FADE_MS) as f32;
    let enter = TOAST_ENTER.as_millis() as f32;
    let fade_from = total - TOAST_FADE_MS as f32;
    element
        .with_animation(
            id,
            Animation::new(Duration::from_millis(hold_ms.max(TOAST_FADE_MS))),
            move |el, t| {
                let now = t * total;
                let entered = if reduced {
                    1.0
                } else {
                    ease_out((now / enter).min(1.0))
                };
                let fade = if now <= fade_from {
                    1.0
                } else {
                    1.0 - ((now - fade_from) / TOAST_FADE_MS as f32).min(1.0)
                };
                el.mt(gpui::px(-6.0 * (1.0 - entered)))
                    .opacity(entered.min(fade))
            },
        )
        .into_any_element()
}
