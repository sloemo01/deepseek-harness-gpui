//! Anchored tooltips matching the oracle `Tooltip`: the bubble hangs off one
//! side of its control after a per-control delay, flips when that side does not
//! fit, and leaves on press or pointer exit.

use std::cell::RefCell;
use std::time::Duration;

use dsh_ui_prelude::{ActiveTheme, components::tooltip_entrance, metrics::radius};
use gpui::{
    AnyElement, App, AvailableSpace, Bounds, InteractiveElement, IntoElement, MouseDownEvent,
    MouseExitEvent, MouseMoveEvent, ParentElement, Pixels, Point, SharedString, Size, Styled,
    Window, div, point, px,
};

/// Preferred side of the anchor.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Side {
    Top,
    Bottom,
    Left,
    Right,
}

/// Smallest distance kept from the window edges.
const MARGIN: f32 = 12.0;
/// Anchor distance of top and bottom bubbles.
const GAP: f32 = 8.0;
/// Anchor distance of left and right bubbles.
const SIDE_GAP: f32 = 10.0;

struct Hover {
    id: SharedString,
    label: SharedString,
    side: Side,
    anchor: Bounds<Pixels>,
    generation: u64,
    visible: bool,
    /// A press hides the bubble until the pointer leaves the control.
    pressed: bool,
    /// The control painted since the overlay last looked.
    seen: bool,
}

#[derive(Default)]
struct Hints {
    hover: Option<Hover>,
    generation: u64,
}

thread_local! {
    static HINTS: RefCell<Hints> = RefCell::default();
}

/// Tooltip for the positioned element this is added to as a child.
pub(super) fn hint(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    side: Side,
    delay_ms: u64,
) -> AnyElement {
    build(id.into(), label.into(), side, delay_ms, true)
}

/// Like [`hint`], for a toggle whose bubble stays up and relabels on press.
pub(super) fn live_hint(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    side: Side,
) -> AnyElement {
    build(id.into(), label.into(), side, 0, false)
}

fn build(
    id: SharedString,
    label: SharedString,
    side: Side,
    delay_ms: u64,
    dismiss_on_press: bool,
) -> AnyElement {
    let seen = (id.clone(), label.clone());
    gpui::canvas(
        move |bounds, window, _| {
            HINTS.with_borrow_mut(|hints| {
                if let Some(hover) = hints.hover.as_mut().filter(|hover| hover.id == seen.0) {
                    hover.anchor = bounds;
                    hover.label = seen.1.clone();
                    hover.seen = true;
                }
            });
            window.insert_hitbox(bounds, gpui::HitboxBehavior::Normal)
        },
        move |bounds, hitbox, window, _| {
            let down_id = id.clone();
            window.on_mouse_event(move |_: &MouseDownEvent, phase, window, _| {
                if dismiss_on_press && phase == gpui::DispatchPhase::Capture {
                    HINTS.with_borrow_mut(|hints| {
                        if let Some(hover) =
                            hints.hover.as_mut().filter(|hover| hover.id == down_id)
                        {
                            hover.pressed = true;
                            if std::mem::take(&mut hover.visible) {
                                window.refresh();
                            }
                        }
                    });
                }
            });
            window.on_mouse_event(move |_: &MouseMoveEvent, phase, window, cx| {
                if phase != gpui::DispatchPhase::Capture {
                    return;
                }
                let over = hitbox.is_hovered(window);
                let generation = HINTS.with_borrow_mut(|hints| {
                    let current = hints.hover.as_ref().is_some_and(|hover| hover.id == id);
                    if over == current {
                        return None;
                    }
                    if !over {
                        if hints.hover.take().is_some_and(|hover| hover.visible) {
                            window.refresh();
                        }
                        return None;
                    }
                    hints.generation += 1;
                    hints.hover = Some(Hover {
                        id: id.clone(),
                        label: label.clone(),
                        side,
                        anchor: bounds,
                        generation: hints.generation,
                        visible: delay_ms == 0,
                        pressed: false,
                        seen: true,
                    });
                    Some(hints.generation)
                });
                match generation {
                    Some(_) if delay_ms == 0 => window.refresh(),
                    Some(generation) => reveal_later(generation, delay_ms, window, cx),
                    None => {}
                }
            });
        },
    )
    .absolute()
    .inset_0()
    .into_any_element()
}

fn reveal_later(generation: u64, delay_ms: u64, window: &Window, cx: &mut App) {
    let handle = window.window_handle();
    let timer = cx
        .background_executor()
        .timer(Duration::from_millis(delay_ms));
    cx.spawn(async move |cx| {
        timer.await;
        let shown = HINTS.with_borrow_mut(|hints| {
            hints
                .hover
                .as_mut()
                .filter(|hover| hover.generation == generation && !hover.pressed)
                .map(|hover| hover.visible = true)
                .is_some()
        });
        if shown {
            let _ = handle.update(cx, |_, window, _| window.refresh());
        }
    })
    .detach();
}

/// Paints the visible bubble above everything else in the window.
pub(super) fn overlay() -> AnyElement {
    gpui::deferred(
        gpui::canvas(
            |_, window, cx| {
                let (id, label, side, anchor) = HINTS.with_borrow_mut(|hints| {
                    let hover = hints.hover.as_mut()?;
                    // The control scrolled or rendered away.
                    if !std::mem::take(&mut hover.seen) || !hover.visible {
                        return None;
                    }
                    Some((
                        hover.id.clone(),
                        hover.label.clone(),
                        hover.side,
                        hover.anchor,
                    ))
                })?;
                let viewport = window.viewport_size();
                let mut bubble = bubble(id, label, viewport.width * 0.5, cx);
                let size = bubble.layout_as_root(AvailableSpace::min_size(), window, cx);
                bubble.prepaint_at(place(anchor, size, viewport, side), window, cx);
                Some(bubble)
            },
            |_, bubble, window, cx| {
                clear_on_exit(window);
                if let Some(mut bubble) = bubble {
                    bubble.paint(window, cx);
                }
            },
        )
        .absolute()
        .size_0(),
    )
    .with_priority(100)
    .into_any_element()
}

fn bubble(id: SharedString, label: SharedString, max_width: Pixels, cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    let body = div()
        .max_w(max_width)
        .px(px(7.0))
        .py(px(3.0))
        .rounded(px(radius::SM))
        .bg(p.alias_tooltip_bg)
        .text_color(p.alias_tooltip_label)
        .font_family(cx.theme().typography.text_family.clone())
        .text_size(px(13.0))
        .line_height(px(20.0))
        .child(label);
    // The entrance animation restarts per control.
    div()
        .id(id)
        .child(tooltip_entrance(body, super::motion::reduced()))
        .into_any_element()
}

/// Oracle `placeTooltip`: the requested side, its opposite, then the
/// perpendicular sides; otherwise the requested side bounded by the window.
fn place(
    anchor: Bounds<Pixels>,
    size: Size<Pixels>,
    viewport: Size<Pixels>,
    side: Side,
) -> Point<Pixels> {
    let margin = px(MARGIN);
    let clamp = |value: Pixels, extent: Pixels, limit: Pixels| {
        value.min(limit - margin - extent).max(margin)
    };
    let x = clamp(
        anchor.center().x - size.width / 2.0,
        size.width,
        viewport.width,
    );
    let y = clamp(
        anchor.center().y - size.height / 2.0,
        size.height,
        viewport.height,
    );
    let at = |side| match side {
        Side::Top => point(x, anchor.top() - px(GAP) - size.height),
        Side::Bottom => point(x, anchor.bottom() + px(GAP)),
        Side::Left => point(anchor.left() - px(SIDE_GAP) - size.width, y),
        Side::Right => point(anchor.right() + px(SIDE_GAP), y),
    };
    let order = match side {
        Side::Top => [Side::Top, Side::Bottom, Side::Right, Side::Left],
        Side::Bottom => [Side::Bottom, Side::Top, Side::Right, Side::Left],
        Side::Left => [Side::Left, Side::Right, Side::Bottom, Side::Top],
        Side::Right => [Side::Right, Side::Left, Side::Bottom, Side::Top],
    };
    let fits = |origin: &Point<Pixels>| {
        origin.x >= margin
            && origin.y >= margin
            && origin.x + size.width <= viewport.width - margin
            && origin.y + size.height <= viewport.height - margin
    };
    order.into_iter().map(at).find(fits).unwrap_or_else(|| {
        let origin = at(side);
        point(
            clamp(origin.x, size.width, viewport.width),
            clamp(origin.y, size.height, viewport.height),
        )
    })
}

/// Forget the hovered control when the pointer leaves the window.
fn clear_on_exit(window: &mut Window) {
    window.on_mouse_event(|_: &MouseExitEvent, _, window, _| {
        if HINTS
            .with_borrow_mut(|hints| hints.hover.take())
            .is_some_and(|hover| hover.visible)
        {
            window.refresh();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::size;

    fn anchor(x: f32, y: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(y)), size(px(28.0), px(28.0)))
    }

    #[test]
    fn bubble_centres_on_its_side() {
        let view = size(px(800.0), px(600.0));
        let bubble = size(px(60.0), px(26.0));
        assert_eq!(
            place(anchor(400.0, 300.0), bubble, view, Side::Top),
            point(px(384.0), px(266.0))
        );
        assert_eq!(
            place(anchor(400.0, 300.0), bubble, view, Side::Right),
            point(px(438.0), px(301.0))
        );
    }

    #[test]
    fn bubble_flips_and_stays_inside_the_window() {
        let view = size(px(800.0), px(600.0));
        let bubble = size(px(60.0), px(26.0));
        assert_eq!(
            place(anchor(400.0, 10.0), bubble, view, Side::Top).y,
            px(46.0)
        );
        assert_eq!(
            place(anchor(770.0, 300.0), bubble, view, Side::Bottom).x,
            px(728.0)
        );
    }
}
