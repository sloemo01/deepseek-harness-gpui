//! The pieces of a floating toolbar in the design system: a layer-2 pill
//! with icon tools, dividers, a count and a drag grip. The UI-feedback
//! toolbar and the Browser annotate toolbar share them.

use dsh_ui_prelude::hint::{Hint, Side, hint};
use dsh_ui_prelude::metrics::radius;
use dsh_ui_prelude::{ActiveTheme, icon};
use gpui::{App, FontWeight, SharedString, div, prelude::*, px};

/// Height of a floating toolbar's pill.
pub(super) const TOOLBAR_HEIGHT: f32 = 36.0;

/// Corner radius of the pill, around the tools' own and the space beside them.
pub(super) const TOOLBAR_RADIUS: f32 = radius::MD;

/// Height of everything in a floating toolbar that has a hint. The hints hang off
/// it, so they stay on one line.
pub(super) const TOOL_SIZE: f32 = 28.0;

/// The space between the glyph of the notes and their number.
const COUNT_GAP: f32 = 4.0;

/// The bubble that the tools of a floating toolbar share.
pub(super) const TOOLBAR_HINTS: &str = "floating-toolbar";

/// An icon button of a floating toolbar, with its hint above it.
/// `selected` marks a mode that is on.
pub(super) fn toolbar_tool(
    id: &'static str,
    glyph: &'static str,
    label: SharedString,
    selected: bool,
    enabled: bool,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    toolbar_tool_with(id, |ink| icon(glyph).medium().size(15.0).color(ink), label, selected, enabled, cx)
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
    let ink = if selected { accent } else { p.alias_label_secondary };
    tool_seat(id, mark(ink), label)
        .when(selected, |tool| tool.bg(gpui::Hsla::from(accent).alpha(0.14)))
        .when(!enabled, |tool| tool.opacity(0.4))
        .when(enabled, |tool| {
            tool.cursor_pointer()
                .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                .active(move |style| style.bg(p.alias_interactive_bg_active))
        })
}

/// The main action of a floating toolbar: a filled tool, and one like the others
/// while it has nothing to do.
pub(super) fn toolbar_action(
    id: &'static str,
    glyph: &'static str,
    label: SharedString,
    enabled: bool,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    if !enabled {
        return toolbar_tool(id, glyph, label, false, false, cx);
    }
    let p = cx.theme().palette;
    tool_seat(id, icon(glyph).medium().size(15.0).color(p.alias_label_primary_foreground), label)
        .bg(p.alias_button_primary_fill)
        .cursor_pointer()
        .hover(move |style| style.bg(p.alias_button_primary_hover))
}

fn tool_seat(id: &'static str, mark: impl IntoElement, label: SharedString) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(TOOL_SIZE))
        .rounded(px(radius::SM))
        .child(mark)
        .child(hint(id, label, Side::Top).within(TOOLBAR_HINTS).live())
}

/// The hairline between groups of a floating toolbar.
pub(super) fn toolbar_divider(cx: &App) -> gpui::Div {
    div()
        .flex_none()
        .w(dsh_ui_prelude::components::hairline())
        .h(px(16.0))
        .mx(px(3.0))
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
        .px(px(4.0))
        .rounded(px(TOOLBAR_RADIUS))
        .bg(p.alias_bg_layer_2)
        .border(dsh_ui_prelude::components::hairline())
        .border_color(p.alias_border_l3)
        .shadow(theme.elevation_prominent(p.alias_border_l4))
}

/// The notes, as a square like the tools beside it. Their number joins the glyph
/// with the first note.
pub(super) fn toolbar_count(count: usize, hint: Option<Hint>, cx: &App) -> gpui::Div {
    let p = cx.theme().palette;
    let number = div()
        .pr(px(2.0))
        .text_size(px(12.0))
        .line_height(px(TOOL_SIZE))
        .font_weight(FontWeight::MEDIUM)
        .text_color(p.alias_label_secondary)
        .child(dsh_ui_prelude::morph::morph("toolbar-count", count.max(1).to_string()));
    div()
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap(px(COUNT_GAP))
        .h(px(TOOL_SIZE))
        .px(px(6.5))
        .rounded(px(radius::SM))
        .hover(move |style| style.bg(p.alias_interactive_bg_hover))
        .child(icon("list-pen-outline").medium().size(15.0).color(p.alias_label_secondary))
        .child(super::motion::row_item("toolbar-count-seat".into(), count > 0, COUNT_GAP, false, number.into_any_element()))
        .children(hint)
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

#[cfg(test)]
mod tests {
    use super::*;

    struct Bar;

    impl gpui::Render for Bar {
        fn render(&mut self, _: &mut gpui::Window, cx: &mut gpui::Context<Self>) -> impl IntoElement {
            let words = |id: &'static str| Some(hint(id, "Words", Side::Top).within(TOOLBAR_HINTS));
            toolbar_pill("bar", cx)
                .child(toolbar_tool("tool", "pause-outline", "Pause".into(), false, true, cx).debug_selector(|| "tool".into()))
                .child(toolbar_count(0, words("count"), cx).debug_selector(|| "count".into()))
                .child(toolbar_action("off", "plus-outline", "Add".into(), false, cx).debug_selector(|| "off".into()))
                .child(toolbar_action("on", "plus-outline", "Add".into(), true, cx).debug_selector(|| "on".into()))
        }
    }

    #[gpui::test]
    fn everything_with_a_hint_has_one_top_edge(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Light));
        let (_, cx) = cx.add_window_view(|_, _| Bar);
        cx.run_until_parked();
        let edges = ["tool", "count", "off", "on"].map(|part| {
            let bounds = cx.debug_bounds(part).expect("it is in the bar");
            (bounds.top(), bounds.bottom())
        });
        assert!(edges.iter().all(|edge| *edge == edges[0]), "{edges:?}");
        let sizes = ["tool", "count"].map(|part| cx.debug_bounds(part).unwrap().size);
        assert_eq!(sizes[0], sizes[1], "the notes are a square like the tools");
    }
}
