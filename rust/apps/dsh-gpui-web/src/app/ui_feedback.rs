//! Annotate the client's own UI. A floating toolbar drives gpui's inspector:
//! pick an element, write a note, repeat, then add every note to the composer
//! as Markdown naming the Rust call site that built each element. The toolbar
//! follows gpui-agentation's; built only with the `agentation` feature.

use dsh_client_agentation::{self as agentation, Pick};
use dsh_ui_prelude::composer::{ComposerInput, Draft};
use dsh_ui_prelude::hint::{Side, hint};
use dsh_ui_prelude::metrics::radius;
use dsh_ui_prelude::{ActiveTheme, Localize, icon};
use gpui::{
    AnyElement, App, Bounds, Context, Entity, Focusable, FontWeight, Global, Inspector,
    KeyDownEvent, MouseButton, MouseMoveEvent, MouseUpEvent, Pixels, Point, SharedString,
    WeakEntity, Window, canvas, div, prelude::*, px,
};

use super::Hero;
use super::cards::{ButtonVariant, button};

const NS: &str = "conversation";
const CARD_WIDTH: f32 = 360.0;
pub(super) const TOOLBAR_HEIGHT: f32 = 44.0;

struct Feedback {
    hero: WeakEntity<Hero>,
    /// Saved notes, numbered on the page in this order.
    notes: Vec<(Pick, String)>,
    /// The note being written for the picked element.
    draft: Option<(Pick, Entity<ComposerInput>)>,
    /// The user stopped picking to use the app; the inspector's last element
    /// is not a pick.
    browsing: bool,
    /// Toolbar position relative to the bottom center of the window.
    offset: Point<Pixels>,
    /// Pointer and offset where a toolbar drag started.
    drag: Option<(Point<Pixels>, Point<Pixels>)>,
}
impl Global for Feedback {}

fn state(cx: &mut App) -> &mut Feedback {
    cx.global_mut::<Feedback>()
}

/// Route the inspector's selections to the overlay; `hero` receives the notes.
pub(super) fn install(hero: WeakEntity<Hero>, cx: &mut App) {
    if cx.has_global::<Feedback>() {
        return;
    }
    agentation::install(cx);
    cx.set_global(Feedback {
        hero,
        notes: Vec::new(),
        draft: None,
        browsing: false,
        offset: Point::default(),
        drag: None,
    });
    cx.set_inspector_renderer(Box::new(render));
}

/// Open the toolbar and start picking, or close it and drop unsent notes.
pub(super) fn toggle(window: &mut Window, cx: &mut App) {
    let closing = window.is_inspector_open();
    window.set_inspector_overlay(true);
    window.toggle_inspector(cx);
    agentation::clear(window, cx);
    let feedback = state(cx);
    feedback.draft = None;
    feedback.browsing = false;
    feedback.drag = None;
    if closing {
        feedback.notes.clear();
    }
}

fn set_picking(picking: bool, window: &mut Window, cx: &mut App) {
    agentation::clear(window, cx);
    let feedback = state(cx);
    feedback.draft = None;
    feedback.browsing = !picking;
    if picking {
        window.start_inspector_picking(cx);
    } else {
        window.stop_inspector_picking(cx);
    }
}

fn save(window: &mut Window, cx: &mut App) {
    let Some((pick, input)) = state(cx).draft.take() else {
        return;
    };
    let note = input.read(cx).draft().text().trim().to_owned();
    if !note.is_empty() {
        state(cx).notes.push((pick, note));
    }
    set_picking(true, window, cx);
}

fn send(window: &mut Window, cx: &mut App) {
    if state(cx).draft.is_some() {
        save(window, cx);
    }
    let notes = std::mem::take(&mut state(cx).notes);
    if notes.is_empty() {
        return;
    }
    let mut text = agentation::markdown(&notes);
    let hero = cx.global::<Feedback>().hero.clone();
    toggle(window, cx);
    let _ = hero.update(cx, |hero, cx| {
        let editor = hero.composer.read(cx).editor();
        editor.update(cx, |input, cx| {
            if !input.draft().text().is_empty() {
                text.insert_str(0, "\n\n");
            }
            input.insert_text(&text, cx);
        });
        window.focus(&editor.read(cx).focus_handle(cx));
        cx.notify();
    });
}

fn render(inspector: &mut Inspector, window: &mut Window, cx: &mut Context<Inspector>) -> AnyElement {
    // Runs the registered element renderers, which capture the selection.
    drop(inspector.render_inspector_states(window, cx));
    window.set_inspector_passthrough(None);
    // gpui takes the inspector out of the window while it renders.
    let picking = inspector.is_picking();
    let browsing = cx.global::<Feedback>().browsing;
    let pick = agentation::pick(window, cx).filter(|_| !browsing);
    let mut layer = div().absolute().inset_0().size_full().children(pins(cx));
    match pick {
        Some(pick) if picking => layer = layer.child(hover_marker(&pick, cx)),
        Some(pick) => layer = layer.child(note_card(&pick, window, cx)),
        None => {}
    }
    layer.child(toolbar(picking, window, cx)).into_any_element()
}

/// The outline of the element under the pointer while picking, tagged with
/// the file and line that build it.
fn hover_marker(pick: &Pick, cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    let accent = p.alias_brand_primary_new_colorprimary_new_color;
    let bounds = pick.bounds;
    let file = pick.source.rsplit('/').next().unwrap_or(&pick.source).to_owned();
    let above = f32::from(bounds.top()) >= 26.0;
    div()
        .absolute()
        .left(bounds.left())
        .top(bounds.top())
        .w(bounds.size.width)
        .h(bounds.size.height)
        .border_1()
        .border_color(accent)
        .rounded(px(radius::SM))
        .bg(gpui::Hsla::from(accent).alpha(0.06))
        .child(
            div()
                .absolute()
                .left(px(-1.0))
                .when(above, |tag| tag.top(px(-24.0)))
                .when(!above, |tag| tag.top(px(2.0)).left(px(2.0)))
                .flex()
                .items_center()
                .gap(px(4.0))
                .h(px(20.0))
                .px(px(6.0))
                .rounded(px(radius::SM))
                .bg(accent)
                .text_size(px(11.0))
                .whitespace_nowrap()
                .text_color(p.alias_label_primary_foreground)
                .child(icon("code-outline").size(12.0).color(p.alias_label_primary_foreground))
                .child(file)
                .child(
                    div()
                        .opacity(0.8)
                        .child(format!("{}×{}", f32::from(bounds.size.width).round(), f32::from(bounds.size.height).round())),
                ),
        )
        .into_any_element()
}

/// A numbered marker on each saved note's element.
fn pins(cx: &App) -> Vec<AnyElement> {
    let p = cx.theme().palette;
    let accent = p.alias_brand_primary_new_colorprimary_new_color;
    cx.global::<Feedback>()
        .notes
        .iter()
        .enumerate()
        .map(|(index, (pick, _))| {
            let bounds = pick.bounds;
            div()
                .absolute()
                .left(bounds.left())
                .top(bounds.top())
                .w(bounds.size.width)
                .h(bounds.size.height)
                .border_1()
                .border_color(gpui::Hsla::from(accent).alpha(0.5))
                .rounded(px(radius::SM))
                .child(
                    div()
                        .absolute()
                        .top(px(-9.0))
                        .left(px(-9.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(18.0))
                        .rounded_full()
                        .bg(accent)
                        .text_size(px(11.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.alias_label_primary_foreground)
                        .child((index + 1).to_string()),
                )
                .into_any_element()
        })
        .collect()
}

/// The floating toolbar: drag grip, Pick, the note count, Add to composer,
/// Clear and Close.
fn toolbar(picking: bool, window: &mut Window, cx: &mut App) -> AnyElement {
    let theme = cx.theme();
    let p = theme.palette;
    let accent = p.alias_brand_primary_new_colorprimary_new_color;
    let feedback = cx.global::<Feedback>();
    let count = feedback.notes.len() + usize::from(feedback.draft.is_some());
    let offset = feedback.offset;
    let dragging = feedback.drag.is_some();
    let viewport = window.viewport_size();
    let tool = |id: &'static str, glyph: &'static str, label: SharedString, selected: bool, enabled: bool| {
        toolbar_tool(id, glyph, label, selected, enabled, cx)
    };
    let divider = || toolbar_divider(cx);
    let bar = toolbar_pill("ui-feedback-toolbar", cx)
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            div()
                .id("ui-feedback-grip")
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .w(px(16.0))
                .h(px(32.0))
                .cursor(if dragging { gpui::CursorStyle::ClosedHand } else { gpui::CursorStyle::OpenHand })
                .child(grip(p.alias_label_tertiary))
                .on_mouse_down(MouseButton::Left, |event, _, cx| {
                    let feedback = state(cx);
                    feedback.drag = Some((event.position, feedback.offset));
                }),
        )
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(6.0))
                .pl(px(2.0))
                .pr(px(8.0))
                .child(div().flex_none().size(px(6.0)).rounded_full().bg(accent))
                .child(
                    div()
                        .text_size(px(13.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.alias_label_primary)
                        .child(cx.t(NS, "native.uiFeedback.title")),
                ),
        )
        .child(divider())
        .child(
            tool(
                "ui-feedback-pick",
                "inspect-outline",
                cx.t(NS, if picking { "native.uiFeedback.stopPicking" } else { "native.uiFeedback.pick" }),
                picking,
                true,
            )
            .on_click(move |_, window, cx| set_picking(!picking, window, cx)),
        )
        .child(toolbar_count(count, cx))
        .child(
            tool("ui-feedback-clear", "trash-outline", cx.t(NS, "native.uiFeedback.clear"), false, count > 0)
                .when(count > 0, |tool| {
                    tool.on_click(|_, window, cx| {
                        state(cx).notes.clear();
                        set_picking(true, window, cx);
                    })
                }),
        )
        .child(divider())
        .child(
            button("ui-feedback-send", cx.t(NS, "native.uiFeedback.add"), ButtonVariant::Primary, count == 0, cx)
                .h(px(32.0))
                .px(px(12.0))
                .text_size(px(13.0))
                .when(count > 0, |button| button.on_click(|_, window, cx| send(window, cx))),
        )
        .child(
            tool("ui-feedback-close", "close-outline", cx.t(NS, "native.uiFeedback.close"), false, true)
                .ml(px(2.0))
                .on_click(|_, window, cx| toggle(window, cx)),
        )
        .child(
            // Lets the toolbar take clicks while picking, and the whole
            // window take the pointer while dragging it.
            canvas(
                move |bounds, window, _| {
                    window.set_inspector_passthrough(Some(if dragging {
                        Bounds::new(Point::default(), window.viewport_size())
                    } else {
                        bounds
                    }));
                },
                move |_, _, window, _| {
                    if !dragging {
                        return;
                    }
                    window.on_mouse_event(|event: &MouseMoveEvent, _, window, cx| {
                        let feedback = state(cx);
                        if let Some((start, origin)) = feedback.drag {
                            feedback.offset = origin + (event.position - start);
                            window.refresh();
                        }
                    });
                    window.on_mouse_event(|_: &MouseUpEvent, _, window, cx| {
                        state(cx).drag = None;
                        window.refresh();
                    });
                },
            )
            .absolute()
            .inset_0()
            .size_full(),
        );
    let half = f32::from(viewport.width) / 2.0;
    let x = f32::from(offset.x).clamp(-half, half);
    let bottom = (24.0 - f32::from(offset.y)).clamp(0.0, (f32::from(viewport.height) - TOOLBAR_HEIGHT).max(0.0));
    div()
        .absolute()
        .left_0()
        .right_0()
        .bottom(px(bottom))
        .flex()
        .justify_center()
        .child(div().relative().left(px(x)).child(bar))
        .into_any_element()
}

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
        .child(icon(glyph).size(16.0).color(if selected {
            accent
        } else {
            p.alias_label_secondary
        }))
        .child(hint(id, label, Side::Top))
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
        .child(count.to_string())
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

/// The note card beside the picked element, with its outline.
fn note_card(pick: &Pick, window: &mut Window, cx: &mut App) -> AnyElement {
    let input = draft_for(pick, window, cx);
    let p = cx.theme().palette;
    let accent = p.alias_brand_primary_new_colorprimary_new_color;
    let bounds = pick.bounds;
    let viewport = window.viewport_size();
    let below = f32::from(bounds.bottom()) + 8.0;
    let top = if below + 200.0 < f32::from(viewport.height) - TOOLBAR_HEIGHT - 32.0 {
        below
    } else {
        (f32::from(bounds.top()) - 208.0).max(8.0)
    };
    let left = f32::from(bounds.left())
        .clamp(8.0, (f32::from(viewport.width) - CARD_WIDTH - 8.0).max(8.0));
    let number = cx.global::<Feedback>().notes.len() + 1;
    let empty = input.read(cx).draft().text().trim().is_empty();
    let outline = div()
        .absolute()
        .left(bounds.left())
        .top(bounds.top())
        .w(bounds.size.width)
        .h(bounds.size.height)
        .border_2()
        .border_color(accent)
        .rounded(px(radius::SM))
        .bg(gpui::Hsla::from(accent).alpha(0.08));
    let card = div()
        .id("ui-feedback-card")
        .absolute()
        .left(px(left))
        .top(px(top))
        .w(px(CARD_WIDTH))
        .flex()
        .flex_col()
        .gap(px(10.0))
        .p(px(12.0))
        .rounded(px(radius::PANEL))
        .bg(p.alias_bg_layer_2)
        .border(dsh_ui_prelude::components::hairline())
        .border_color(p.alias_border_l3)
        .shadow(cx.theme().elevation_prominent(p.alias_border_l4))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_key_down(|event: &KeyDownEvent, window, cx| {
            if event.keystroke.key == "escape" {
                cx.stop_propagation();
                set_picking(true, window, cx);
            }
        })
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .text_size(px(12.0))
                .text_color(p.alias_label_secondary)
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .size(px(18.0))
                        .rounded_full()
                        .bg(accent)
                        .text_size(px(11.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.alias_label_primary_foreground)
                        .child(number.to_string()),
                )
                .child(icon("code-outline").size(14.0).color(p.alias_label_secondary))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(dsh_ui_prelude::components::truncated(pick.source.clone())),
                ),
        )
        .child(
            div()
                .min_h(px(72.0))
                .max_h(px(160.0))
                .px(px(10.0))
                .py(px(8.0))
                .rounded(px(radius::LG))
                .border(dsh_ui_prelude::components::hairline())
                .border_color(p.alias_border_l4)
                .bg(p.alias_bg_layer_1)
                .text_size(px(14.0))
                .line_height(px(22.0))
                .text_color(p.alias_label_primary)
                .child(input),
        )
        .child(
            div()
                .flex()
                .justify_end()
                .gap(px(8.0))
                .child(
                    button("ui-feedback-cancel", cx.t(NS, "native.uiFeedback.cancel"), ButtonVariant::Outline, false, cx)
                        .on_click(|_, window, cx| set_picking(true, window, cx)),
                )
                .child(
                    button("ui-feedback-save", cx.t(NS, "native.uiFeedback.save"), ButtonVariant::Primary, empty, cx)
                        .when(!empty, |button| button.on_click(|_, window, cx| save(window, cx))),
                ),
        );
    div()
        .absolute()
        .inset_0()
        .child(outline)
        .child(card)
        .into_any_element()
}

/// The note editor for `pick`, focused when the pick is new.
fn draft_for(pick: &Pick, window: &mut Window, cx: &mut App) -> Entity<ComposerInput> {
    if let Some((current, input)) = &cx.global::<Feedback>().draft
        && current.source == pick.source
        && current.element == pick.element
    {
        return input.clone();
    }
    let placeholder = cx.t(NS, "native.uiFeedback.placeholder");
    let input = cx.new(|cx| ComposerInput::new(Draft::new(""), placeholder, cx));
    let focus = input.read(cx).focus_handle(cx);
    window.defer(cx, move |window, _| window.focus(&focus));
    state(cx).draft = Some((pick.clone(), input.clone()));
    input
}
