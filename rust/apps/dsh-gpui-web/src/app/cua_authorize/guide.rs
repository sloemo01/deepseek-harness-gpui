//! The permission guide pinned over System Settings: while the user is asked
//! to add DSH's helper to Accessibility or Screen Recording, a small panel sits
//! across the bottom of System Settings' window with an arrow up to the list,
//! "Drag … into the list above", and the helper's chip to drag from.
//!
//! The panel follows System Settings' window, shows only while System
//! Settings (or DSH, during the drag) is in front, and closes when the
//! permission is allowed or the section is left.
use dsh_ui_prelude::metrics::radius;
use dsh_ui_prelude::{ActiveTheme, Locale};
use gpui::{
    AnyWindowHandle, App, Bounds, Context, MouseButton, MouseDownEvent, MouseMoveEvent, Render, SharedString, Window,
    WindowBounds, WindowKind, WindowOptions, div, img, point, prelude::*, px, size,
};

use super::drag::{self, PressArm};
use super::locales;
use super::model::LaunchApplication;

unsafe extern "C" {
    fn dsh_window_follow_settings(view: *mut std::ffi::c_void, height: f64, inset: f64) -> bool;
}

/// The panel's height, and its distance from System Settings' window edges.
const HEIGHT: f32 = 64.;
const INSET: f32 = 12.;
/// How often the panel follows System Settings' window.
pub(super) const FOLLOW_INTERVAL: std::time::Duration = std::time::Duration::from_millis(250);

pub(super) struct SettingsGuide {
    application: LaunchApplication,
    locale: Locale,
    press: PressArm,
}

/// Open the guide for `application`. It stays hidden until [`follow`] finds
/// System Settings in front.
pub(super) fn open(application: LaunchApplication, locale: Locale, cx: &mut App) -> anyhow::Result<AnyWindowHandle> {
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(point(px(0.), px(0.)), size(px(480.), px(HEIGHT))))),
        titlebar: None,
        focus: false,
        show: false,
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        ..WindowOptions::default()
    };
    let window =
        cx.open_window(options, |_, cx| cx.new(|_| SettingsGuide { application, locale, press: PressArm::default() }))?;
    Ok(window.into())
}

/// Keep the guide on System Settings' window; whether it is shown.
pub(super) fn follow(guide: AnyWindowHandle, cx: &mut App) -> bool {
    guide
        .update(cx, |_, window, _| {
            let view = crate::app::live_view::host_view(window);
            if view.is_null() {
                return false;
            }
            // SAFETY: AppKit calls on the main thread, where GPUI runs this.
            unsafe { dsh_window_follow_settings(view, HEIGHT as f64, INSET as f64) }
        })
        .unwrap_or(false)
}

/// Close the guide window.
pub(super) fn close(guide: AnyWindowHandle, cx: &mut App) {
    let _ = guide.update(cx, |_, window, _| window.remove_window());
}

impl Render for SettingsGuide {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        let text = locales::get(self.locale, locales::keys::DRAG_ABOVE);
        let (before, after) = text.split_once("{application}").unwrap_or((text, ""));
        let _ = window;
        let arrow = div()
            .flex()
            .flex_col()
            .items_center()
            .flex_none()
            .child(dsh_ui_prelude::icon("chevron-up-outline").size(16.0).color(p.alias_label_primary))
            .child(div().w(px(2.0)).h(px(10.0)).mt(px(-6.0)).rounded(px(1.0)).bg(p.alias_label_primary));
        div()
            .size_full()
            .flex()
            .items_center()
            .gap(px(10.0))
            .px(px(14.0))
            .rounded(px(radius::LG))
            .border(dsh_ui_prelude::components::hairline())
            .border_color(p.alias_border_l2)
            .bg(p.alias_bg_layer_1)
            .text_color(p.alias_label_primary)
            .text_size(px(13.0))
            .child(arrow)
            .children(
                (!before.trim().is_empty())
                    .then(|| div().flex_none().child(SharedString::from(before.trim().to_owned()))),
            )
            .child(self.chip(cx))
            .children(
                (!after.trim().is_empty())
                    .then(|| div().flex_1().min_w_0().truncate().child(SharedString::from(after.trim().to_owned()))),
            )
    }
}

impl SettingsGuide {
    /// The helper's chip: a press and a short move starts the file drag.
    fn chip(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        let icon = self.application.icon.as_deref().and_then(super::decode_icon);
        let path = self.application.path.clone();
        div()
            .id("cua-settings-guide-chip")
            .flex()
            .items_center()
            .gap(px(6.0))
            .flex_none()
            .h(px(32.0))
            .pl(px(4.0))
            .pr(px(10.0))
            .rounded(px(radius::SM))
            .border(dsh_ui_prelude::components::hairline())
            .border_color(p.alias_border_l2)
            .bg(p.alias_bg_layer_2)
            .hover(|style| style.bg(p.alias_interactive_bg_hover))
            .cursor_grab()
            .child(dsh_ui_prelude::icon("drag-handle-outline").size(16.0).color(p.alias_label_tertiary))
            .children(icon.map(|icon| img(icon).size(px(20.0)).flex_none()))
            .child(SharedString::from(self.application.name.clone()))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|guide, event: &MouseDownEvent, _, _| guide.press.arm(event.position)),
            )
            .on_mouse_up(MouseButton::Left, cx.listener(|guide, _: &gpui::MouseUpEvent, _, _| guide.press.clear()))
            .on_mouse_move(cx.listener(move |guide, event: &MouseMoveEvent, window, cx| {
                if event.pressed_button != Some(MouseButton::Left) {
                    return;
                }
                if !guide.press.take_past_threshold(event.position) {
                    return;
                }
                if drag::begin_file_drag(window, &path, event.position) {
                    cx.notify();
                }
            }))
    }
}
