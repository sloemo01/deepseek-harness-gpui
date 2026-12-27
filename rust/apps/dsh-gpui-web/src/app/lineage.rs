//! Subagent header breadcrumb: the ancestor title that precedes the sibling
//! switcher (`conversation.session.header.lineage`).
//!
//! Values follow the oracle header crumb (`ConversationRoot.module.css:120-170`):
//! an ancestor is a plain `.crumb` button — `max-width: 220px`, `padding: 4px 8px`,
//! `radius-md`, `14px/20px` `label-tertiary` ink that lifts to
//! `interactive-bg-hover` under the pointer. The current child crumb is the
//! switcher's own trigger instead (see `switcher.rs`): `28px` tall,
//! `3px 2px` padding, `radius-sm`, `14px/20px` weight 500 in `label-primary`
//! with a 244px cap. The `/` between crumbs is `14px/20px` `label-caption`.

use dsh_ui_prelude::ActiveTheme;
use dsh_ui_prelude::gpui::prelude::*;
use dsh_ui_prelude::gpui::{AnyElement, App, SharedString, Window, div, px};
use dsh_ui_prelude::metrics::radius;

/// `ConversationRoot.module.css:143-158` — `.crumb` `max-width: 220px`,
/// `padding: 4px 8px`.
pub(crate) const CRUMB_MAX_WIDTH: f32 = 220.0;
pub(crate) const CRUMB_PADDING_X: f32 = 8.0;
pub(crate) const CRUMB_PADDING_Y: f32 = 4.0;
/// `:151` — `border-radius: var(--dsw-radius-md)`.
pub(crate) const CRUMB_RADIUS: f32 = radius::MD;
/// `:152-153` — `font-size: 14px`, `line-height: 20px`.
pub(crate) const CRUMB_FONT: f32 = 14.0;
pub(crate) const CRUMB_LINE: f32 = 20.0;
/// `:136-141` — the `/` between crumbs.
pub(crate) const SEPARATOR_FONT: f32 = 14.0;
pub(crate) const SEPARATOR_LINE: f32 = 20.0;
/// One ancestor title in the breadcrumb. The oracle renders a non-subagent
/// crumb as the plain `.crumb` button, so its ink stays tertiary and only the
/// hover wash marks the press target.
pub(crate) fn ancestor_title(
    title: SharedString,
    open: impl Fn(&mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    div()
        .id("subagent-root-crumb")
        .flex()
        .items_center()
        .max_w(px(CRUMB_MAX_WIDTH))
        .px(px(CRUMB_PADDING_X))
        .py(px(CRUMB_PADDING_Y))
        .rounded(px(CRUMB_RADIUS))
        .truncate()
        .whitespace_nowrap()
        .text_size(px(CRUMB_FONT))
        .line_height(px(CRUMB_LINE))
        .text_color(p.alias_label_tertiary)
        .cursor_pointer()
        .hover(move |style| style.bg(p.alias_interactive_bg_hover))
        .on_click(move |_: &gpui::ClickEvent, window, cx| open(window, cx))
        .child(title)
        .into_any_element()
}

/// The `/` between one breadcrumb level and the next.
pub(crate) fn separator(cx: &App) -> AnyElement {
    div()
        .flex_none()
        .text_size(px(SEPARATOR_FONT))
        .line_height(px(SEPARATOR_LINE))
        .text_color(cx.theme().palette.alias_label_caption)
        .child("/")
        .into_any_element()
}
