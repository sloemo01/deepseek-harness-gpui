//! Native window behaviour mirroring the Electron `BrowserWindow` configuration.

use gpui::{
    App, Bounds, Div, InteractiveElement, IntoElement, ParentElement, SharedString, Styled,
    TitlebarOptions, WindowBackgroundAppearance, WindowBounds, WindowControlArea, WindowOptions,
    div, point, px, size,
};

use crate::icons::icon;
use crate::metrics::window as m;
use crate::theme::{ActiveTheme, Platform};

/// Unsigned development fallback from the TypeScript packaging environment.
const DEFAULT_DESKTOP_APP_ID: &str = "com.deepseek.harness";
const PACKAGED_DESKTOP_APP_ID: Option<&str> = option_env!("DSH_DESKTOP_APP_ID");

const fn reverse_dns_app_id(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.is_empty() {
        return false;
    }
    let mut labels = 1;
    let mut label_bytes = 0;
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte == b'.' {
            if label_bytes == 0 {
                return false;
            }
            labels += 1;
            label_bytes = 0;
        } else if byte.is_ascii_alphanumeric() || byte == b'-' {
            label_bytes += 1;
        } else {
            return false;
        }
        index += 1;
    }
    labels > 1 && label_bytes > 0
}

const DESKTOP_APP_ID: &str = match PACKAGED_DESKTOP_APP_ID {
    Some(value) => {
        assert!(
            reverse_dns_app_id(value),
            "DSH_DESKTOP_APP_ID must be a reverse-DNS application identifier"
        );
        value
    }
    None => DEFAULT_DESKTOP_APP_ID,
};

/// Primary window options: 1280×820 centred, 520×600 minimum, macOS `hiddenInset`
/// with traffic lights at (16, 18) over sidebar vibrancy, Windows hidden titlebar.
pub fn main_window_options(cx: &App, platform: Platform, title: SharedString) -> WindowOptions {
    let bounds = Bounds::centered(None, size(px(m::DEFAULT_SIZE.0), px(m::DEFAULT_SIZE.1)), cx);
    let (tx, ty) = m::TRAFFIC_LIGHT_POSITION;
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some(title),
            appears_transparent: platform != Platform::Linux,
            traffic_light_position: (platform == Platform::MacOs).then(|| point(px(tx), px(ty))),
        }),
        window_min_size: Some(size(px(m::MIN_SIZE.0), px(m::MIN_SIZE.1))),
        window_background: if platform.has_vibrancy() {
            WindowBackgroundAppearance::Blurred
        } else {
            WindowBackgroundAppearance::Opaque
        },
        app_id: Some(DESKTOP_APP_ID.into()),
        focus: true,
        show: true,
        ..Default::default()
    }
}

/// Leading inset the header keeps clear of the macOS traffic lights.
pub fn leading_chrome_clearance(platform: Platform, fullscreen: bool) -> f32 {
    match (platform, fullscreen) {
        (Platform::MacOs, false) => m::MAC_LEADING_CLEARANCE,
        (Platform::MacOs, true) => m::MAC_LEADING_CLEARANCE_FULLSCREEN,
        _ => 0.0,
    }
}

/// Windows caption buttons standing in for Electron's `titleBarOverlay`
/// (minimize / maximize / close, 46×40, hit-tested natively via [`WindowControlArea`]).
pub fn windows_caption_controls(cx: &App) -> Div {
    let p = cx.theme().palette;
    let button = |id: &'static str, area: WindowControlArea, glyph: &'static str, danger: bool| {
        div()
            .id(id)
            .flex()
            .items_center()
            .justify_center()
            .w(px(m::WINDOWS_CAPTION_BUTTON_WIDTH))
            .h(px(m::WINDOWS_TITLEBAR_HEIGHT))
            .window_control_area(area)
            .text_color(p.alias_label_primary)
            .hover(move |s| {
                if danger {
                    s.bg(p.alias_state_error_primary).text_color(gpui::white())
                } else {
                    s.bg(p.alias_interactive_bg_hover)
                }
            })
            .child(icon(glyph).size(12.0).color(p.alias_label_primary))
            .into_any_element()
    };
    div()
        .flex()
        .flex_none()
        .h(px(m::WINDOWS_TITLEBAR_HEIGHT))
        .child(button(
            "caption-min",
            WindowControlArea::Min,
            "drag-handle-outline",
            false,
        ))
        .child(button(
            "caption-max",
            WindowControlArea::Max,
            "fullscreen-outline",
            false,
        ))
        .child(button(
            "caption-close",
            WindowControlArea::Close,
            "close-outline",
            true,
        ))
}
