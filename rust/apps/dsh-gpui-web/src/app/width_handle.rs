//! The transcript's width handles (`ConversationWidthControls`): drag either
//! edge of the active conversation to widen or narrow the reading column; the
//! width is kept under `dsh.conversation.contentWidth`, as in the oracle.

use dsh_ui_prelude::{ActiveTheme, metrics::conversation as cv};
use gpui::{AnyElement, Context, MouseButton, div, prelude::*, px};

use super::Hero;

/// `WIDTH_PREF_KEY`.
const WIDTH_PREF_KEY: &str = "dsh.conversation.contentWidth";
/// Height of the solid middle of the hover line, and of each fade beside it.
const LINE_SOLID: f32 = 16.0;
const LINE_FADE: f32 = 28.0;

/// A drag of one handle.
#[derive(Clone, Copy)]
struct Drag {
    right: bool,
    origin: f32,
    base: f32,
    latest: f32,
}

/// Pointer state of the two handles.
#[derive(Default)]
pub(super) struct WidthHandles {
    drag: Option<Drag>,
    /// The hovered side and the pointer's window height.
    hover: Option<(bool, f32)>,
    /// Window height of the handles' top edge, from the last paint.
    top: std::rc::Rc<std::cell::Cell<f32>>,
}

impl WidthHandles {
    /// Read the stored width (`readWidthPreference`) into the shared metrics.
    pub(super) fn restore() -> Self {
        let stored = crate::platform::local_storage()
            .and_then(|storage| storage.get_item(WIDTH_PREF_KEY).ok().flatten())
            .and_then(|raw| raw.trim().parse::<f32>().ok())
            .filter(|value| value.is_finite() && *value > 0.0);
        cv::set_user_content_width(stored);
        Self::default()
    }
}

/// `outwardWidth`: dragging a handle away from the centre widens both sides.
fn outward_width(drag: &Drag) -> f32 {
    let dx = drag.latest - drag.origin;
    drag.base + if drag.right { dx } else { -dx } * 2.0
}

/// Left offset and width of the handle on one side, or `None` when the
/// column leaves no room (`min(10px, (100% - content) / 2 - 48px)`).
fn handle_frame(column: f32, gutter: f32, content: f32, right: bool) -> Option<(f32, f32)> {
    let width = cv::WIDTH_HANDLE_MAX.min((column - content) / 2.0 - 2.0 * cv::WIDTH_HANDLE_GAP);
    if width <= 0.0 {
        return None;
    }
    let centre = (column - gutter) / 2.0;
    let left = if right {
        centre + content / 2.0 + cv::WIDTH_HANDLE_GAP
    } else {
        centre - content / 2.0 - cv::WIDTH_HANDLE_GAP - width
    };
    Some((left, width))
}

impl Hero {
    /// Both handles over a transcript area `inner` wide inside a conversation
    /// column `column` wide, hidden while the conversation is not active.
    pub(super) fn width_handles(
        &self,
        column: f32,
        inner: f32,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        if self.embedded() || self.turn.session.is_none() {
            return Vec::new();
        }
        let content = cv::chat_content_width(column);
        let gutter = super::composer::scroll_gutter();
        [false, true]
            .into_iter()
            .filter_map(|right| {
                let (left, width) = handle_frame(inner, gutter, content, right)?;
                Some(self.width_handle(right, left, width, column, cx))
            })
            .collect()
    }

    fn width_handle(
        &self,
        right: bool,
        left: f32,
        width: f32,
        column: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let dragging = self.width_handles.drag.is_some_and(|drag| drag.right == right);
        let hover_y = match self.width_handles.hover {
            Some((side, y)) if side == right => Some(y),
            _ => None,
        };
        let line_y = hover_y
            .filter(|_| dragging || self.width_handles.drag.is_none())
            .map(|y| y - self.width_handles.top.get());
        let color = p.alias_scrollbar_bg_l1;
        let transparent = gpui::Rgba { a: 0.0, ..color };
        let line = line_y.map(|y| {
            let top = y - LINE_SOLID / 2.0 - LINE_FADE;
            div()
                .absolute()
                .top(px(top))
                .w(px(2.0))
                .rounded(px(2.0))
                .map(|line| if right { line.left(px(4.0)) } else { line.right(px(4.0)) })
                .flex()
                .flex_col()
                .child(div().h(px(LINE_FADE)).w_full().bg(gpui::linear_gradient(
                    180.0,
                    gpui::linear_color_stop(transparent, 0.0),
                    gpui::linear_color_stop(color, 1.0),
                )))
                .child(div().h(px(LINE_SOLID)).w_full().bg(color))
                .child(div().h(px(LINE_FADE)).w_full().bg(gpui::linear_gradient(
                    180.0,
                    gpui::linear_color_stop(color, 0.0),
                    gpui::linear_color_stop(transparent, 1.0),
                )))
        });
        let hero = cx.weak_entity();
        div()
            .id(if right { "width-handle-right" } else { "width-handle-left" })
            .absolute()
            .top_0()
            .bottom_0()
            .left(px(left))
            .w(px(width))
            .cursor_col_resize()
            .on_hover(cx.listener(move |hero, hovered: &bool, _, cx| {
                if !*hovered && hero.width_handles.hover.is_some_and(|(side, _)| side == right) {
                    hero.width_handles.hover = None;
                    cx.notify();
                }
            }))
            .on_mouse_move(cx.listener(move |hero, event: &gpui::MouseMoveEvent, _, cx| {
                if hero.width_handles.drag.is_none() {
                    hero.width_handles.hover = Some((right, f32::from(event.position.y)));
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |hero, event: &gpui::MouseDownEvent, _, cx| {
                    let x = f32::from(event.position.x);
                    let base = cv::resolve_content_width(column, cv::user_content_width());
                    hero.width_handles.drag = Some(Drag { right, origin: x, base, latest: x });
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .child({
                let top = self.width_handles.top.clone();
                gpui::canvas(|_, _, _| (), move |bounds, (), _, _| top.set(f32::from(bounds.top())))
                    .absolute()
                    .inset_0()
            })
            .children(line)
            .when(dragging, |handle| {
                handle.child(
                    gpui::canvas(
                        |_, _, _| (),
                        move |_, (), window, _| {
                            let moved = hero.clone();
                            window.on_mouse_event(move |event: &gpui::MouseMoveEvent, _, window, cx| {
                                let _ = moved.update(cx, |hero, cx| {
                                    let Some(drag) = hero.width_handles.drag.as_mut() else {
                                        return;
                                    };
                                    drag.latest = f32::from(event.position.x);
                                    let width = outward_width(drag);
                                    hero.width_handles.hover =
                                        Some((right, f32::from(event.position.y)));
                                    cv::set_user_content_width(Some(cv::resolve_content_width(
                                        column,
                                        Some(width),
                                    )));
                                    hero.sync_composer(window, cx);
                                    cx.notify();
                                });
                            });
                            let ended = hero.clone();
                            window.on_mouse_event(move |_: &gpui::MouseUpEvent, _, window, cx| {
                                let _ = ended.update(cx, |hero, cx| {
                                    let Some(drag) = hero.width_handles.drag.take() else {
                                        return;
                                    };
                                    if drag.latest != drag.origin {
                                        let width =
                                            cv::resolve_content_width(column, Some(outward_width(&drag)));
                                        cv::set_user_content_width(Some(width));
                                        let saved = crate::platform::local_storage().map(|storage| {
                                            storage.set_item(WIDTH_PREF_KEY, &width.to_string())
                                        });
                                        if let Some(Err(error)) = saved {
                                            log::warn!("transcript width was not saved: {error:?}");
                                        }
                                    }
                                    hero.width_handles.hover = None;
                                    hero.sync_composer(window, cx);
                                    cx.notify();
                                });
                            });
                        },
                    )
                    .size_full(),
                )
            })
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dragging_outward_widens_both_sides() {
        let drag = Drag { right: true, origin: 100.0, base: 700.0, latest: 130.0 };
        assert_eq!(outward_width(&drag), 760.0);
        let drag = Drag { right: false, origin: 100.0, base: 700.0, latest: 130.0 };
        assert_eq!(outward_width(&drag), 640.0);
    }

    #[test]
    fn handles_sit_beside_the_transcript_and_vanish_when_cramped() {
        assert_eq!(handle_frame(1207.0, 7.0, 800.0, true), Some((1024.0, 10.0)));
        assert_eq!(handle_frame(1207.0, 7.0, 800.0, false), Some((166.0, 10.0)));
        assert_eq!(handle_frame(860.0, 7.0, 800.0, true), None);
    }
}
