//! Keyboard, focus, scroll and window-chrome helpers shared by migrated components.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt, AnyElement, App, Div, ElementId, Global, Instant, InteractiveElement,
    IntoElement, ListState, MouseButton, ParentElement, ScrollHandle, SharedString, Stateful,
    StatefulInteractiveElement, Styled, Window, WindowControlArea, div, prelude::FluentBuilder, px,
    relative,
};

use crate::icons::icon;
use crate::metrics::{radius, scrollbar};
use crate::theme::{ActiveTheme, Elevation, Theme};

pub fn tooltip_entrance<E: IntoElement + Styled + 'static>(
    bubble: E,
    reduced_motion: bool,
) -> AnyElement {
    if reduced_motion {
        return bubble.into_any_element();
    }
    bubble
        .with_animation(
            "tooltip-in",
            Animation::new(Duration::from_millis(150))
                .with_easing(dsh_client_ui_core::layout::metrics::motion::ease_in_out),
            |bubble, opacity| bubble.opacity(opacity),
        )
        .into_any_element()
}

/// Last input modality, replacing the web `data-input-modality` attribute so focus
/// rings appear only for keyboard navigation (`:focus-visible`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InputModality {
    #[default]
    Pointer,
    Keyboard,
}

struct ModalityState(InputModality);
impl Global for ModalityState {}

impl InputModality {
    pub fn init(cx: &mut App) {
        cx.set_global(ModalityState(Self::Pointer));
    }

    pub fn current(cx: &App) -> Self {
        cx.try_global::<ModalityState>()
            .map_or(Self::Pointer, |s| s.0)
    }

    /// Record a modality change; returns whether it changed (callers re-render).
    pub fn set(cx: &mut App, modality: Self) -> bool {
        let changed = Self::current(cx) != modality;
        if changed {
            cx.set_global(ModalityState(modality));
        }
        changed
    }
}

/// `:focus-visible` ring for focusable elements.
pub trait FocusRing: InteractiveElement + Styled + Sized {
    /// Outward 2px ring when focused by keyboard.
    fn focus_ring(self, cx: &App) -> Self {
        if InputModality::current(cx) != InputModality::Keyboard {
            return self;
        }
        let ring = cx.theme().focus_ring();
        self.focus(move |style| style.shadow(vec![ring]))
    }

    /// Ring drawn inside the box (`outline-offset: -2px`) for controls flush with a clipping row.
    fn focus_ring_inset(self, cx: &App) -> Self {
        let keyboard = InputModality::current(cx) == InputModality::Keyboard;
        let color = cx.theme().focus_ring_color();
        let base = self
            .border(px(crate::metrics::focus::RING_WIDTH))
            .border_color(gpui::transparent_black());
        if keyboard {
            base.focus(move |style| style.border_color(color))
        } else {
            base
        }
    }
}

impl<T: InteractiveElement + Styled + Sized> FocusRing for T {}

/// Window drag behaviour for custom titlebar regions (`data-window-drag` / `-webkit-app-region: drag`).
pub trait WindowDragRegion: InteractiveElement + Sized {
    fn window_drag_region(self) -> Self {
        self.window_control_area(WindowControlArea::Drag)
            .on_mouse_down(MouseButton::Left, |event, window, _| {
                if event.click_count == 2 {
                    window.titlebar_double_click();
                } else if cfg!(not(target_os = "windows")) {
                    window.start_window_move();
                }
            })
    }
}

impl<T: InteractiveElement + Sized> WindowDragRegion for T {}

/// 28px ghost icon button (`.iconButton`): label-secondary glyph, hover fill, 8px radius.
pub fn icon_button(
    id: impl Into<ElementId>,
    glyph: &'static str,
    glyph_size: f32,
    cx: &App,
) -> gpui::Stateful<Div> {
    let p = cx.theme().palette;
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(crate::metrics::sidebar::ICON_BUTTON))
        .hit_slop(
            px(crate::touch::pick(0.0, 4.0)),
            crate::touch::slop(crate::metrics::sidebar::ICON_BUTTON),
        )
        .rounded(px(radius::SM))
        .cursor_pointer()
        .text_color(p.alias_label_secondary)
        .hover(move |s| s.bg(p.alias_interactive_bg_hover))
        .active(move |s| s.bg(p.alias_interactive_bg_active))
        .child(icon(glyph).size(glyph_size))
}

/// Visual track and thumb of the primitive `Switch` (`Switch.module.css`).
/// Interaction, labelling and disabled state stay on the owning control.
pub fn switch_visual(checked: bool, cx: &App) -> Div {
    let p = cx.theme().palette;
    div()
        .flex()
        .flex_none()
        .items_center()
        .w(px(36.0))
        .h(px(20.0))
        .p(px(2.0))
        .rounded(px(radius::PILL))
        .bg(if checked {
            p.alias_brand_primary
        } else {
            p.alias_border_l3
        })
        .when(checked, |d| d.justify_end())
        .when(!checked, |d| d.justify_start())
        .child(
            div()
                .size(px(16.0))
                .rounded(px(radius::PILL))
                .bg(if checked {
                    p.alias_label_primary_foreground
                } else {
                    p.alias_switch_thumb
                }),
        )
}

static HAIRLINE_BITS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0x3f00_0000); // 0.5f32

/// Width of the oracle's `0.5px` borders: browsers draw sub-pixel borders at
/// one device pixel, so the width is `1 / scale` and never below 0.5.
pub fn hairline() -> gpui::Pixels {
    px(f32::from_bits(
        HAIRLINE_BITS.load(std::sync::atomic::Ordering::Relaxed),
    ))
}

/// Publish the window scale factor that [`hairline`] derives its width from.
pub fn set_hairline_scale(scale: f32) {
    let width = (1.0 / scale.max(1.0)).max(0.5);
    HAIRLINE_BITS.store(width.to_bits(), std::sync::atomic::Ordering::Relaxed);
}

/// Single-line text that ends in an ellipsis when the final layout width is
/// narrower than the text. The vendored GPUI text cache keys truncation on the
/// measured width, so flex-basis-zero columns re-shape at their final width.
pub fn truncated(text: impl IntoElement) -> Div {
    // Block layout hands the text leaf the box's definite width, so the
    // ellipsis is measured at the final width instead of a flex probe width.
    div()
        .block()
        .min_w_0()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis()
        .child(text)
}

pub fn marquee_travel(scroll_width: f32, client_width: f32) -> Option<(f32, u64)> {
    let range = scroll_width - client_width;
    (range > 8.0).then(|| (range, (range / 0.03).round() as u64))
}

pub fn marquee_label(text: SharedString, animation: Option<(Instant, bool)>) -> Div {
    let label = truncated(text.clone());
    let Some((start, reduced)) = animation else {
        return label;
    };
    // Only the title is painted again while it moves; at its end it rests.
    let resting = std::rc::Rc::new(std::cell::Cell::new(false));
    let rests = resting.clone();
    let paint = move |bounds: gpui::Bounds<gpui::Pixels>, window: &mut gpui::Window, cx: &mut App| {
            if bounds.is_empty() {
                return;
            }
            let text = text.clone();
            let text = if text.contains('\n') {
                SharedString::from(text.replace('\n', " "))
            } else {
                text
            };
            let style = window.text_style();
            let rem = window.rem_size();
            let font_size = style.font_size.to_pixels(rem);
            let run = style.to_run(text.len());
            let line =
                window
                    .text_system()
                    .shape_line(text.clone(), font_size, &[run.clone()], None);
            let line_height = style.line_height_in_pixels(rem);
            let Some((range, duration)) = marquee_travel(
                f32::from(line.width).round(),
                f32::from(bounds.size.width).round(),
            ) else {
                let mut runs = vec![run];
                let text = cx
                    .text_system()
                    .line_wrapper(style.font(), font_size)
                    .truncate_line(text, bounds.size.width, "…", &mut runs);
                let resting = window
                    .text_system()
                    .shape_line(text, font_size, &runs, None);
                let _ = resting.paint(bounds.origin, line_height, window, cx);
                rests.set(true);
                return;
            };
            let progress = if reduced {
                1.0
            } else {
                (gpui::frame_now().saturating_duration_since(start).as_secs_f32() * 1000.0 / duration as f32).min(1.0)
            };
            rests.set(progress >= 1.0);
            let origin = bounds.origin - gpui::point(px(range * progress), px(0.0));
            window.with_glyph_edge_fade(
                bounds,
                px(12.0),
                px(if progress < 1.0 { 12.0 } else { 0.0 }),
                |window| {
                    let _ = line.paint(origin, line_height, window, cx);
                },
            );
    };
    let paint = std::rc::Rc::new(paint);
    let seat = gpui::live("marquee", std::time::Duration::from_secs(3600), move |_| {
        let paint = paint.clone();
        gpui::canvas(|_, _, _| (), move |bounds, (), window, cx| paint(bounds, window, cx)).size_full()
    })
    .changing_at(move |at| if resting.get() { 1.0 } else { at });
    div()
        .relative()
        .min_w_0()
        .overflow_hidden()
        .child(label.opacity(0.0))
        .child(div().absolute().inset_0().child(seat))
}

/// Vertical scroll region with the themed 5px overlay thumb (`scrollbar.css`).
/// `handle` must be kept by the owning view so the thumb tracks the offset across frames.
pub fn scroll_area(
    id: impl Into<ElementId>,
    handle: &ScrollHandle,
    elevation: Elevation,
    content: impl IntoElement,
    cx: &App,
) -> Div {
    scroll_area_rows(div().id(id).child(content), handle, elevation, cx)
}

/// Scroll area whose direct children can be revealed by index with `ScrollHandle::scroll_to_item`.
pub(crate) fn scroll_area_rows(
    scroller: Stateful<Div>,
    handle: &ScrollHandle,
    elevation: Elevation,
    cx: &App,
) -> Div {
    let theme: &Theme = cx.theme();
    let viewport = handle.bounds().size.height;
    let max = handle.max_offset().height;
    let thumb: Option<AnyElement> = (max > px(0.5) && viewport > px(0.0)).then(|| {
        let content_height = viewport + max;
        let ratio = (viewport / content_height).clamp(0.05, 1.0);
        let progress = (-handle.offset().y / max).clamp(0.0, 1.0);
        let thumb_color = theme.scrollbar_thumb(elevation, false);
        let thumb_hover = theme.scrollbar_thumb(elevation, true);
        div()
            .absolute()
            .top_0()
            .bottom_0()
            .right_0()
            .w(px(scrollbar::WIDTH))
            .child(
                div()
                    .absolute()
                    .left_0()
                    .w_full()
                    .h(relative(ratio))
                    .top(relative(progress * (1.0 - ratio)))
                    .rounded(px(scrollbar::WIDTH))
                    .bg(thumb_color)
                    .hover(move |s| s.bg(thumb_hover)),
            )
            .into_any_element()
    });
    div()
        .relative()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .child(
            scroller
                .flex()
                .flex_col()
                .size_full()
                .overflow_y_scroll()
                .track_scroll(handle),
        )
        .children(thumb)
}

/// Vertical variable-height virtualized list region with the same themed
/// overlay thumb as [`scroll_area`]. The [`ListState`] remains view-owned, so
/// item measurement and logical scroll anchors survive frames.
pub fn list_scroll_area(
    state: &ListState,
    elevation: Elevation,
    content: impl IntoElement,
    cx: &App,
) -> Div {
    let theme: &Theme = cx.theme();
    let viewport = state.viewport_bounds().size.height;
    let max = state.max_offset_for_scrollbar().height;
    let thumb: Option<AnyElement> = (max > px(0.5) && viewport > px(0.0)).then(|| {
        let content_height = viewport + max;
        let ratio = (viewport / content_height).clamp(0.05, 1.0);
        let progress = (-state.scroll_px_offset_for_scrollbar().y / max).clamp(0.0, 1.0);
        let thumb_color = theme.scrollbar_thumb(elevation, false);
        let thumb_hover = theme.scrollbar_thumb(elevation, true);
        div()
            .absolute()
            .top_0()
            .bottom_0()
            .right_0()
            .w(px(scrollbar::WIDTH))
            .child(
                div()
                    .absolute()
                    .left_0()
                    .w_full()
                    .h(relative(ratio))
                    .top(relative(progress * (1.0 - ratio)))
                    .rounded(px(scrollbar::WIDTH))
                    .bg(thumb_color)
                    .hover(move |s| s.bg(thumb_hover)),
            )
            .into_any_element()
    });
    div()
        .relative()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .child(div().flex().flex_col().size_full().child(content))
        .children(thumb)
}

/// Re-render the owning view while a pointer scroll moves a [`scroll_area`].
pub fn notify_on_scroll(window: &mut Window) {
    window.refresh();
}
