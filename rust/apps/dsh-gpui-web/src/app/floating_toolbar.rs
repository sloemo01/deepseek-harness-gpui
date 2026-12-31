//! The pieces of a floating toolbar in the design system: a layer-2 pill
//! with icon tools, dividers, a count and a drag grip. The UI-feedback
//! toolbar and the Browser annotate toolbar share them.

use dsh_ui_prelude::hint::{Side, hint};
use dsh_ui_prelude::metrics::radius;
use dsh_ui_prelude::{ActiveTheme, icon};
use gpui::{App, SharedString, div, prelude::*, px};

/// Height of a floating toolbar's pill.
pub(super) const TOOLBAR_HEIGHT: f32 = 44.0;

/// The bubble that the tools of a floating toolbar share.
pub(super) const TOOLBAR_HINTS: &str = "floating-toolbar";

/// A 32 px icon button of a floating toolbar, with its hint above it.
/// `selected` marks a mode that is on.
pub(super) fn toolbar_tool(
    id: &'static str,
    glyph: &'static str,
    label: SharedString,
    selected: bool,
    enabled: bool,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    toolbar_tool_with(id, |ink| icon(glyph).size(16.0).color(ink), label, selected, enabled, cx)
}

pub(super) fn toolbar_tool_with<E: IntoElement>(
    id: &'static str,
    mark: impl FnOnce(gpui::Rgba) -> E,
    label: SharedString,
    selected: bool,
    enabled: bool,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    let p = cx.theme().palette;
    let accent = p.alias_brand_primary_new_colorprimary_new_color;
    div()
        .id(id)
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(32.0))
        .rounded(px(radius::MD))
        .when(selected, |tool| tool.bg(gpui::Hsla::from(accent).alpha(0.14)))
        .when(!enabled, |tool| tool.opacity(0.4))
        .when(enabled, |tool| {
            tool.cursor_pointer()
                .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                .active(move |style| style.bg(p.alias_interactive_bg_active))
        })
        .child(mark(if selected { accent } else { p.alias_label_secondary }))
        .child(hint(id, label, Side::Top).within(TOOLBAR_HINTS).live())
}

/// The hairline between groups of a floating toolbar.
pub(super) fn toolbar_divider(cx: &App) -> gpui::Div {
    div()
        .flex_none()
        .w(dsh_ui_prelude::components::hairline())
        .h(px(20.0))
        .mx(px(4.0))
        .bg(cx.theme().palette.alias_border_l3)
}

/// The pill of a floating toolbar: layer 2, hairline, prominent shadow.
pub(super) fn toolbar_pill(id: &'static str, cx: &App) -> gpui::Stateful<gpui::Div> {
    let theme = cx.theme();
    let p = theme.palette;
    div()
        .id(id)
        .relative()
        .flex()
        .items_center()
        .gap(px(2.0))
        .h(px(TOOLBAR_HEIGHT))
        .pl(px(4.0))
        .pr(px(6.0))
        .rounded(px(radius::LG))
        .bg(p.alias_bg_layer_2)
        .border(dsh_ui_prelude::components::hairline())
        .border_color(p.alias_border_l3)
        .shadow(theme.elevation_prominent(p.alias_border_l4))
}

/// The count of notes, as a pill with the note glyph.
pub(super) fn toolbar_count(count: usize, cx: &App) -> gpui::Div {
    let p = cx.theme().palette;
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(4.0))
        .h(px(24.0))
        .px(px(8.0))
        .mx(px(2.0))
        .rounded(px(radius::PILL))
        .bg(p.alias_interactive_bg_hover)
        .text_size(px(12.0))
        .text_color(p.alias_label_secondary)
        .child(icon("list-pen-outline").size(13.0).color(p.alias_label_secondary))
        .child(dsh_ui_prelude::morph::morph("toolbar-count", count.to_string()))
}

/// Six dots in two columns.
pub(super) fn grip(color: gpui::Rgba) -> impl IntoElement {
    let dot = move || div().size(px(2.5)).rounded_full().bg(color);
    div()
        .flex()
        .gap(px(3.0))
        .child(div().flex().flex_col().gap(px(3.0)).child(dot()).child(dot()).child(dot()))
        .child(div().flex().flex_col().gap(px(3.0)).child(dot()).child(dot()).child(dot()))
}
