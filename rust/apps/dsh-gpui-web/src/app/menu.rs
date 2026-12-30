//! The translucent dropdown card and rows of the oracle `Menu` component.

use dsh_ui_prelude::{
    ActiveTheme,
    hint::shortcut_keys,
    icon,
    menu_style::{self, MenuStyle},
};
use gpui::{App, ElementId, SharedString, Stateful, div, prelude::*, px};

/// Clearance between a composer menu card and its trigger.
pub(super) const COMPOSER_GAP: f32 = 8.0;

/// The empty card. It keeps the pointer from what it covers.
pub(super) fn card(cx: &App) -> gpui::Div {
    let p = cx.theme().palette;
    div()
        .menu_card()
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
    .pl(px(menu_style::INDENT))
}

/// One action row: icon, label and the command's shortcut. `None` draws the
/// row disabled, and an empty `glyph` leaves the icon out.
pub(super) fn row(
    id: impl Into<ElementId>,
    glyph: &'static str,
    label: SharedString,
    keys: Vec<String>,
    tone: Option<Tone>,
    cx: &App,
) -> Stateful<gpui::Div> {
    let p = cx.theme().palette;
    let ink = if tone == Some(Tone::Danger) {
        p.alias_state_error_primary
    } else {
        p.alias_menu_icon
    };
    let mark = (!glyph.is_empty()).then(|| icon(glyph).size(14.0).color(ink).into_any_element());
    marked_row(id, mark, label, keys, tone, cx)
}

/// A row that starts with a drawn mark instead of a named icon.
pub(super) fn marked_row(
    id: impl Into<ElementId>,
    mark: Option<gpui::AnyElement>,
    label: SharedString,
    keys: Vec<String>,
    tone: Option<Tone>,
    cx: &App,
) -> Stateful<gpui::Div> {
    let p = cx.theme().palette;
    let text = if tone == Some(Tone::Danger) {
        p.alias_state_error_primary
    } else {
        p.alias_label_primary
    };
    div()
        .id(id)
        .menu_row()
        .text_color(text)
        .map(|row| match tone {
            Some(_) => row
                .cursor_pointer()
                .hover(move |style| style.bg(p.alias_interactive_bg_hover)),
            None => row.opacity(0.4).cursor_not_allowed(),
        })
        .children(mark)
        .child(
            div()
                .flex_1()
                .whitespace_nowrap()
                // A phone may be narrower than the longest label.
                .when(dsh_ui_prelude::touch::is(), |label| {
                    label.min_w_0().overflow_hidden().text_ellipsis()
                })
                .child(label),
        )
        .when(!keys.is_empty(), |row| {
            row.child(
                shortcut_keys(keys, cx)
                    .ml(px(12.0))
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

/// The name of a group of rows.
pub(super) fn label(text: SharedString, cx: &App) -> gpui::Div {
    div()
        .menu_label()
        .text_color(cx.theme().palette.alias_label_tertiary)
        .child(text)
}

/// A row to choose, with a mark at its end while it is the current one.
pub(super) fn choice(
    id: impl Into<ElementId>,
    glyph: &'static str,
    label: SharedString,
    chosen: bool,
    cx: &App,
) -> Stateful<gpui::Div> {
    row(id, glyph, label, Vec::new(), Some(Tone::Normal), cx).child(mark(chosen, cx))
}

/// The end of a row that can be chosen. Its place stays when the row is not.
pub(super) fn mark(chosen: bool, cx: &App) -> gpui::Div {
    div()
        .flex_none()
        .size(px(14.0))
        .ml(px(12.0))
        .when(chosen, |seat| {
            seat.child(icon("check-outline").size(14.0).color(cx.theme().palette.alias_label_primary))
        })
}

pub(super) fn separator(cx: &App) -> impl IntoElement {
    div()
        .menu_separator()
        .h(dsh_ui_prelude::components::hairline())
        .bg(cx.theme().palette.alias_border_l2)
}
