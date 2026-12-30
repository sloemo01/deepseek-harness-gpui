//! A single-line source switch for the import preview. The buttons share spare
//! width without shrinking their labels, and the thumb follows their layout.

use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

use dsh_client_ui_primitives::units::u131b::controls::segmented_index_after_key;
use dsh_ui_prelude::{
    ActiveTheme, FocusRing, InputModality,
    metrics::{focus as focus_metrics, motion, radius},
};
use gpui::{
    AnyElement, App, Bounds, FocusHandle, FontWeight, Hsla, Instant, Pixels, ScrollHandle, Window,
    canvas, div, fill, linear_color_stop, linear_gradient, point, prelude::*, px, size,
};

use super::{SourceKind, t};

const INSET: f32 = 4.;
const HEIGHT: f32 = 28.;

type Choose = Rc<dyn Fn(SourceKind, &mut Window, &mut App)>;

#[derive(Clone, Copy, PartialEq)]
struct Thumb {
    left: Pixels,
    width: Pixels,
}

impl Thumb {
    fn between(self, target: Self, t: f32) -> Self {
        Self {
            left: self.left + (target.left - self.left) * t,
            width: self.width + (target.width - self.width) * t,
        }
    }
}

#[derive(Clone, Copy)]
struct Measure {
    viewport: Pixels,
    shown: SourceKind,
    focused: Option<SourceKind>,
    target: Thumb,
}

#[derive(Default)]
struct Layout {
    previous: Option<Measure>,
    slide: Option<(Thumb, Instant)>,
}

impl Layout {
    fn measure(&mut self, next: Measure, reduced: bool, now: Instant) -> (Thumb, bool) {
        let previous = self.previous.replace(next);
        let recenter = previous.is_none_or(|old| {
            old.shown != next.shown
                || old.viewport != next.viewport
                || old.target != next.target
                || next
                    .focused
                    .is_some_and(|focused| old.focused != Some(focused))
        });
        if !reduced && let Some(old) = previous.filter(|p| p.viewport == next.viewport) {
            if old.shown != next.shown {
                self.slide = Some((self.at(old.target, now), now));
            } else if old.target != next.target {
                self.slide = None;
            }
        } else {
            self.slide = None;
        }
        (self.at(next.target, now), recenter)
    }

    fn at(&mut self, target: Thumb, now: Instant) -> Thumb {
        if let Some((from, started)) = self.slide {
            let t = now.duration_since(started).as_secs_f32() / 0.160;
            if t < 1. {
                return from.between(target, motion::cubic_bezier((0.25, 0.1, 0.25, 1.), t));
            }
            self.slide = None;
        }
        target
    }
}

#[derive(Default)]
pub(super) struct SourceSwitch {
    scroll: ScrollHandle,
    focus: RefCell<BTreeMap<SourceKind, FocusHandle>>,
    layout: Rc<RefCell<Layout>>,
}

impl SourceSwitch {
    pub(super) fn view(
        &self,
        kinds: impl Iterator<Item = SourceKind>,
        shown: SourceKind,
        disabled: bool,
        language: &str,
        choose: Choose,
        cx: &App,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let tabs = Rc::new(
            kinds
                .map(|kind| {
                    let mut handles = self.focus.borrow_mut();
                    let handle = handles
                        .entry(kind)
                        .or_insert_with(|| cx.focus_handle().tab_index(0).tab_stop(true));
                    (kind, handle.clone())
                })
                .collect::<Vec<_>>(),
        );
        let thumb = self.thumb(shown, tabs.clone(), disabled, cx);
        let buttons = tabs.iter().enumerate().map(|(index, (kind, focus))| {
            let kind = *kind;
            let label = kind.label();
            let click = choose.clone();
            let key = choose.clone();
            let choices = tabs.clone();
            div()
                .id(label)
                .debug_selector(move || format!("segment-{label}"))
                .flex()
                .flex_grow()
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .h(px(HEIGHT))
                .px(px(8.))
                .rounded(px(radius::SM))
                .whitespace_nowrap()
                .text_size(px(13.))
                .line_height(px(20.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(if kind == shown {
                    p.alias_label_primary
                } else {
                    p.alias_label_secondary
                })
                .when(disabled, |tab| tab.opacity(0.4))
                .when(!disabled, |tab| {
                    tab.track_focus(focus)
                        // The explicit padding leaves room for the inset focus ring.
                        .focus_ring_inset(cx)
                        .px(px(8. - focus_metrics::RING_WIDTH))
                        .cursor_pointer()
                        .hover(move |style| style.text_color(p.alias_label_primary))
                        .on_click(move |_, window, cx| click(kind, window, cx))
                        .on_key_down(move |event, window, cx| {
                            let key_name = event.keystroke.key.as_str();
                            let next = segmented_index_after_key(key_name, index, choices.len())
                                .or_else(|| matches!(key_name, "enter" | "space").then_some(index));
                            if let Some(next) = next {
                                let (kind, focus) = &choices[next];
                                cx.stop_propagation();
                                focus.focus(window);
                                key(*kind, window, cx);
                            }
                        })
                })
                .child(t(language, label))
        });
        let fade_color = Hsla::from(p.alias_bg_layer_2).blend(p.alias_interactive_bg_hover.into());
        div()
            .relative()
            .flex_none()
            .min_w_0()
            .rounded(px(radius::MD))
            .bg(p.alias_interactive_bg_hover)
            .overflow_hidden()
            .child(
                div()
                    .id("connectors-import-source")
                    .debug_selector(|| "connectors-import-source".into())
                    .relative()
                    .flex()
                    .gap(px(2.))
                    .p(px(INSET))
                    .overflow_x_scroll()
                    .track_scroll(&self.scroll)
                    .child(thumb)
                    .children(buttons),
            )
            .child(edge_fades(self.scroll.clone(), fade_color))
            .into_any_element()
    }

    fn thumb(
        &self,
        shown: SourceKind,
        tabs: Rc<Vec<(SourceKind, FocusHandle)>>,
        disabled: bool,
        cx: &App,
    ) -> impl IntoElement {
        let scroll = self.scroll.clone();
        let layout = self.layout.clone();
        let p = cx.theme().palette;
        let fill_color = p.alias_bg_layer_1;
        let shadows = cx.theme().elevation_soft(p.alias_border_l3);
        canvas(
            move |_, window, cx| {
                // The scroll handle measures all direct children before this
                // canvas prepaints. Child zero is the canvas itself.
                let button = |index| scroll.bounds_for_item(index + 1);
                let index = tabs.iter().position(|(kind, _)| *kind == shown)?;
                let selected = button(index)?;
                let viewport = scroll.bounds();
                let offset = scroll.offset().x;
                let keyed = (!disabled && InputModality::current(cx) == InputModality::Keyboard)
                    .then(|| tabs.iter().position(|(_, focus)| focus.is_focused(window)))
                    .flatten();
                let now = Instant::now();
                let mut layout = layout.borrow_mut();
                let (thumb, recenter) = layout.measure(
                    Measure {
                        viewport: viewport.size.width,
                        shown,
                        focused: keyed.map(|index| tabs[index].0),
                        target: Thumb {
                            left: selected.left() - viewport.left(),
                            width: selected.size.width,
                        },
                    },
                    crate::platform::reduced_motion(),
                    now,
                );
                let center = if recenter {
                    let bounds = keyed.and_then(button).unwrap_or(selected);
                    let target = (viewport.center().x - bounds.center().x)
                        .clamp(-scroll.max_offset().width, px(0.));
                    ((target - offset).abs() > px(0.01)).then_some(target)
                } else {
                    None
                };
                if let Some(target) = center {
                    let scroll = scroll.clone();
                    window.defer(cx, move |window, _| {
                        scroll.set_offset(point(target, px(0.)));
                        window.refresh();
                    });
                }
                if layout.slide.is_some() {
                    window.request_animation_frame();
                }
                Some(Bounds::new(
                    point(viewport.left() + thumb.left + offset, selected.top()),
                    size(thumb.width, selected.size.height),
                ))
            },
            move |_, thumb, window, _| {
                if let Some(bounds) = thumb {
                    let corners = gpui::Corners::all(px(radius::SM));
                    window.paint_shadows(bounds, corners, &shadows);
                    window.paint_quad(fill(bounds, fill_color).corner_radii(corners));
                }
            },
        )
        .absolute()
        .left(px(INSET))
        .top(px(INSET))
        .size_0()
    }

    #[cfg(test)]
    pub(super) fn offset(&self) -> Pixels {
        self.scroll.offset().x
    }
}

fn edge_fades(scroll: ScrollHandle, color: Hsla) -> impl IntoElement {
    canvas(
        move |_, _, _| {
            let offset = -scroll.offset().x;
            (
                offset > px(INSET),
                scroll.max_offset().width - offset > px(INSET + 1.),
            )
        },
        move |bounds, (start, end), window, _| {
            let width = px(24.).min(bounds.size.width / 2.);
            for (draw, angle, x) in [
                (start, 270., bounds.left()),
                (end, 90., bounds.right() - width),
            ] {
                if draw {
                    let fade = linear_gradient(
                        angle,
                        linear_color_stop(color.opacity(0.), 0.),
                        linear_color_stop(color, 1.),
                    );
                    let edge = Bounds::new(point(x, bounds.top()), size(width, bounds.size.height));
                    window.paint_quad(fill(edge, fade));
                }
            }
        },
    )
    .absolute()
    .inset_0()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn thumb_slides_only_after_selection_and_reveals_keyboard_focus() {
        let mut layout = Layout::default();
        let start = Instant::now();
        let first = Measure {
            viewport: px(200.),
            shown: SourceKind::Codex,
            focused: None,
            target: Thumb {
                left: px(4.),
                width: px(60.),
            },
        };
        let last = Measure {
            shown: SourceKind::Antigravity,
            target: Thumb {
                left: px(160.),
                width: px(74.),
            },
            ..first
        };
        assert!(layout.measure(first, false, start) == (first.target, true));
        assert!(layout.measure(first, false, start) == (first.target, false));
        assert!(layout.measure(last, false, start) == (first.target, true));
        let (moving, recenter) = layout.measure(last, false, start + Duration::from_millis(80));
        assert!(!recenter);
        assert!(first.target.left < moving.left && moving.left < last.target.left);
        assert!(first.target.width < moving.width && moving.width < last.target.width);
        let focused = Measure {
            focused: Some(SourceKind::KimiCode),
            ..last
        };
        assert!(
            layout.measure(focused, false, start + Duration::from_millis(160))
                == (last.target, true)
        );
        assert!(layout.slide.is_none());
        assert!(
            layout.measure(first, true, start + Duration::from_millis(160)) == (first.target, true)
        );
        assert!(layout.slide.is_none());
    }
}
