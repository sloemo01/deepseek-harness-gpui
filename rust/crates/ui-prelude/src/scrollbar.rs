//! Draggable vertical scrollbar that can hide while the pointer is elsewhere.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Bounds, DispatchPhase, HitboxBehavior, Instant, MouseButton, MouseDownEvent, MouseExitEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, Rgba, ScrollHandle, Styled, Window, canvas, fill, point,
    px, size,
};

use crate::metrics::scrollbar::WIDTH;

const MIN_THUMB: f32 = 24.0;
/// `.quietBars`: the thumb stays this long after the pointer leaves.
const LINGER: Duration = Duration::from_millis(500);
/// `.quietBars`: linear fade that follows [`LINGER`].
const FADE: Duration = Duration::from_millis(200);

/// What a [`Scrollbar`] reads and moves.
pub trait Scroller: Clone + 'static {
    /// Pixels the content is longer than its viewport.
    fn span(&self) -> f32;
    /// Pixels the content is scrolled down.
    fn at(&self) -> f32;
    fn scroll_to(&self, at: f32);
}

impl Scroller for ScrollHandle {
    fn span(&self) -> f32 {
        f32::from(self.max_offset().height)
    }

    fn at(&self) -> f32 {
        -f32::from(self.offset().y)
    }

    fn scroll_to(&self, at: f32) {
        self.set_offset(point(self.offset().x, px(-at)));
    }
}

/// Pointer state of one scrollbar. The view that owns the scroller keeps it.
#[derive(Clone, Default)]
pub struct Scrollbar {
    /// Pointer grip inside the dragged thumb.
    drag: Rc<Cell<Option<Pixels>>>,
    hovered: Rc<Cell<bool>>,
    inside: Rc<Cell<bool>>,
    left_at: Rc<Cell<Option<Instant>>>,
}

impl Scrollbar {
    /// A bar for `handle`, filling the height of its positioned parent. The
    /// caller places it horizontally. `column_gap` is the distance from the
    /// bar's right edge to its column's; the thumb shows only while the
    /// pointer is over that column, which starts at the window's left edge.
    pub fn in_left_column(
        &self,
        handle: &ScrollHandle,
        thumb_color: Rgba,
        hover_color: Rgba,
        column_gap: Pixels,
    ) -> gpui::Canvas<gpui::Hitbox> {
        self.bar(handle, thumb_color, hover_color, Some(column_gap))
    }

    /// A bar that shows whenever `handle` can scroll, placed like
    /// [`Self::in_left_column`].
    pub fn always(
        &self,
        handle: &impl Scroller,
        thumb_color: Rgba,
        hover_color: Rgba,
    ) -> gpui::Canvas<gpui::Hitbox> {
        self.bar(handle, thumb_color, hover_color, None)
    }

    fn bar(
        &self,
        handle: &impl Scroller,
        thumb_color: Rgba,
        hover_color: Rgba,
        column_gap: Option<Pixels>,
    ) -> gpui::Canvas<gpui::Hitbox> {
        let bar = self.clone();
        let handle = handle.clone();
        canvas(
            |bounds, window, _| {
                window.insert_hitbox(bounds, HitboxBehavior::BlockMouseExceptScroll)
            },
            move |track, hitbox, window, _| {
                if let Some(gap) = column_gap {
                    bar.follow_pointer(track.right() + gap, window);
                }
                let max = handle.span();
                let height = f32::from(track.size.height);
                if max <= 0.5 || height <= 0.0 {
                    bar.drag.set(None);
                    return;
                }
                let length = thumb_length(height, max);
                let progress = (handle.at() / max).clamp(0.0, 1.0);
                let thumb = Bounds::new(
                    point(track.left(), track.top() + px((height - length) * progress)),
                    size(track.size.width, px(length)),
                );
                let over = bar.drag.get().is_some()
                    || (hitbox.is_hovered(window) && thumb.contains(&window.mouse_position()));
                bar.hovered.set(over);
                let visible =
                    if column_gap.is_none() || bar.drag.get().is_some() || bar.inside.get() {
                        1.0
                    } else {
                        let left = bar.left_at.get().map(|at| at.elapsed());
                        if left.is_some_and(|left| left < LINGER + FADE) {
                            window.request_frame_here();
                        }
                        quiet_opacity(left)
                    };
                if visible > 0.0 {
                    let mut color = if over { hover_color } else { thumb_color };
                    color.a *= visible;
                    window.paint_quad(fill(thumb, color).corner_radii(track.size.width / 2.0));
                }

                let scroll_to = move |handle: &_, pointer: Pixels, grip: Pixels| {
                    let travel = (height - length).max(1.0);
                    let at = (f32::from(pointer - grip - track.top()) / travel).clamp(0.0, 1.0);
                    Scroller::scroll_to(handle, at * max);
                };
                window.on_mouse_event({
                    let (drag, handle, hitbox) = (bar.drag.clone(), handle.clone(), hitbox.clone());
                    move |event: &MouseDownEvent, phase, window, cx| {
                        if phase != DispatchPhase::Bubble
                            || event.button != MouseButton::Left
                            || !hitbox.is_hovered(window)
                        {
                            return;
                        }
                        let grip = if thumb.contains(&event.position) {
                            event.position.y - thumb.top()
                        } else {
                            px(length / 2.0)
                        };
                        drag.set(Some(grip));
                        scroll_to(&handle, event.position.y, grip);
                        window.only_drags(|window| window.refresh());
                        cx.stop_propagation();
                    }
                });
                window.on_mouse_event({
                    let (drag, hovered) = (bar.drag.clone(), bar.hovered.clone());
                    let scope = window.motion_scope();
                    move |event: &MouseMoveEvent, phase, window, _| {
                        if phase != DispatchPhase::Capture {
                            return;
                        }
                        if let Some(grip) = drag.get() {
                            window.only_drags(|window| {
                                let before = handle.at();
                                scroll_to(&handle, event.position.y, grip);
                                if handle.at() != before {
                                    scope.invalidate(window);
                                }
                            });
                        } else if hovered.get()
                            != (hitbox.is_hovered(window) && thumb.contains(&event.position))
                        {
                            window.refresh();
                        }
                    }
                });
                let drag = bar.drag;
                window.on_mouse_event(move |_: &MouseUpEvent, _, window, _| {
                    if drag.take().is_some() {
                        window.refresh();
                    }
                });
            },
        )
        .absolute()
        .top_0()
        .bottom_0()
        .w(px(WIDTH))
    }

    /// Track whether the pointer is left of `column_right`. Menus over the
    /// column count as inside, as they do in the oracle.
    fn follow_pointer(&self, column_right: Pixels, window: &mut Window) {
        let set = {
            let bar = self.clone();
            move |inside: bool, window: &mut Window| {
                if bar.inside.replace(inside) != inside {
                    bar.left_at.set((!inside).then(Instant::now));
                    window.refresh();
                }
            }
        };
        window.on_mouse_event({
            let set = set.clone();
            move |event: &MouseMoveEvent, phase, window, _| {
                if phase == DispatchPhase::Capture {
                    set(event.position.x < column_right, window);
                }
            }
        });
        window.on_mouse_event(move |_: &MouseExitEvent, phase, window, _| {
            if phase == DispatchPhase::Capture {
                set(false, window);
            }
        });
    }
}

fn thumb_length(track: f32, max_offset: f32) -> f32 {
    (track * track / (track + max_offset)).clamp(MIN_THUMB.min(track), track)
}

/// Thumb opacity `left` after the pointer left, or before it ever entered.
fn quiet_opacity(left: Option<Duration>) -> f32 {
    left.map_or(0.0, |left| {
        1.0 - (left.saturating_sub(LINGER).as_secs_f32() / FADE.as_secs_f32()).min(1.0)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thumb_lingers_then_fades() {
        assert_eq!(quiet_opacity(None), 0.0);
        assert_eq!(quiet_opacity(Some(Duration::from_millis(499))), 1.0);
        assert!((quiet_opacity(Some(Duration::from_millis(600))) - 0.5).abs() < 1e-3);
        assert_eq!(quiet_opacity(Some(Duration::from_millis(700))), 0.0);
    }

    #[test]
    fn thumb_is_proportional_and_grabbable() {
        assert_eq!(thumb_length(400.0, 400.0), 200.0);
        assert_eq!(thumb_length(400.0, 100_000.0), MIN_THUMB);
        assert_eq!(thumb_length(10.0, 100_000.0), 10.0);
    }
}
