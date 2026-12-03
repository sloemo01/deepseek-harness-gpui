//! The translucent dropdown card and rows of the oracle `Menu` component.

use dsh_ui_prelude::{ActiveTheme, hint::shortcut_keys, icon, metrics::radius};
use gpui::{App, ElementId, SharedString, Stateful, div, prelude::*, px};

/// The empty card. It keeps the pointer from what it covers.
pub(super) fn card(cx: &App) -> gpui::Div {
    let p = cx.theme().palette;
    div()
        .flex()
        .flex_col()
        .p(px(4.0))
        .rounded(px(radius::LG))
        .backdrop_filter(px(40.0), 1.5)
        .bg(p.menu_surface_fill)
        .shadow(cx.theme().elevation_prominent(p.alias_border_l1))
        .text_color(p.alias_label_primary)
        .occlude()
}

/// A card that fits its rows between the oracle's width bounds.
pub(super) fn surface(cx: &App) -> gpui::Div {
    card(cx).min_w(px(144.0)).max_w(px(360.0))
}

/// One action row: icon, label and the command's shortcut. `None` draws the
/// row disabled, and an empty `glyph` leaves the icon out.
/// A row without an icon whose label lines up with the rows that have one.
pub(super) fn indented_row(
    id: impl Into<ElementId>,
    label: SharedString,
    enabled: bool,
    cx: &App,
) -> Stateful<gpui::Div> {
    row(
        id,
        "",
        label,
        Vec::new(),
        enabled.then_some(Tone::Normal),
        cx,
    )
    .pl(px(28.0))
}

pub(super) fn row(
    id: impl Into<ElementId>,
    glyph: &'static str,
    label: SharedString,
    keys: Vec<String>,
    tone: Option<Tone>,
    cx: &App,
) -> Stateful<gpui::Div> {
    let p = cx.theme().palette;
    let danger = tone == Some(Tone::Danger);
    let (text, ink) = if danger {
        (p.alias_state_error_primary, p.alias_state_error_primary)
    } else {
        (p.alias_label_primary, p.alias_menu_icon)
    };
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(6.0))
        .h(px(34.0))
        .px(px(8.0))
        .rounded(px(radius::MD))
        .text_size(px(13.0))
        .line_height(px(20.0))
        .text_color(text)
        .map(|row| match tone {
            Some(_) => row
                .cursor_pointer()
                .hover(move |style| style.bg(p.alias_interactive_bg_hover)),
            None => row.opacity(0.4).cursor_not_allowed(),
        })
        .when(!glyph.is_empty(), |row| {
            row.child(icon(glyph).size(14.0).color(ink))
        })
        .child(div().flex_1().whitespace_nowrap().child(label))
        .when(!keys.is_empty(), |row| {
            row.child(
                shortcut_keys(keys, cx)
                    .text_size(px(11.0))
                    .text_color(p.alias_label_caption),
            )
        })
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Tone {
    Normal,
    Danger,
}

pub(super) fn separator(cx: &App) -> impl IntoElement {
    div()
        .flex_none()
        .my(px(3.0))
        .mx(px(8.0))
        .h(dsh_ui_prelude::components::hairline())
        .bg(cx.theme().palette.alias_border_l2)
}
