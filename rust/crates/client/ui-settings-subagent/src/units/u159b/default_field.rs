//! The default route is independent of permission to select an explicit model.
use dsh_ui_prelude::gpui::{
    self, App, Div, Entity, FocusHandle, MouseButton, ScrollHandle, Window, prelude::*,
};
use dsh_ui_prelude::menu_style::MenuStyle;
use dsh_ui_prelude::retry_row::{RETRY_SPIN, retry_row};
use dsh_ui_prelude::{ActiveTheme, FocusRing, Locale, div, icon, metrics::radius, px};

use super::{
    CatalogStatus, Dispatch, Gesture, SubagentModelSelectionCardState, copy,
    view::{candidate_groups, setting_text},
};

struct Picker {
    focus: FocusHandle,
    active: Option<usize>,
    scroll: ScrollHandle,
    /// The choices shown when Retry was pressed, while it spins.
    held: Option<Vec<Choice>>,
}

fn retry_catalog(picker: &Entity<Picker>, shown: Vec<Choice>, dispatch: &Dispatch, window: &mut Window, cx: &mut App) {
    picker.update(cx, |state, cx| {
        state.held = Some(shown);
        cx.notify();
        cx.spawn(async move |picker, cx| {
            cx.background_executor().timer(RETRY_SPIN).await;
            let _ = picker.update(cx, |state, cx| {
                state.held = None;
                cx.notify();
            });
        })
        .detach();
    });
    dispatch(Gesture::RetryCatalog, window, cx);
}

#[derive(Clone)]
struct Choice {
    heading: Option<String>,
    label: String,
    route: Option<String>,
}

pub(super) fn render(
    models: &SubagentModelSelectionCardState,
    disabled: bool,
    locale: Locale,
    dispatch: &Dispatch,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let p = cx.theme().palette;
    let inherit = copy(locale, "subagentDefaultModelInherit");
    let selected = models.default_candidates.iter().find(|row| row.selected);
    let label = selected.map_or_else(
        || inherit.to_owned(),
        |row| {
            if row.available {
                format!("{} · {}", row.model_name, row.provider_name)
            } else {
                format!("{}/{}", row.provider, row.model)
            }
        },
    );
    // The height, corners and border of the number fields above it.
    let trigger = div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(8.))
        .w_full()
        .h(px(36.))
        .px(px(12.))
        .border_1()
        .border_color(p.alias_border_l4)
        .rounded(px(radius::LG))
        .bg(p.alias_bg_layer_3)
        .text_size(px(13.))
        .line_height(px(19.5))
        .text_color(p.alias_label_primary)
        .child(div().min_w_0().truncate().child(label))
        .child(icon("chevron-down-outline").size(12.));
    // Without room for both, the field takes a line of its own: the text keeps
    // the free space beside it, and the field has all of it below.
    let row = div().flex().flex_wrap().items_center().gap_x(px(24.)).gap_y(px(10.)).py(px(14.)).child({
        let mut text = setting_text(copy(locale, "subagentDefaultModel"), copy(locale, "subagentDefaultModelHint"), cx);
        text.style().flex_grow = Some(10_000.);
        text.flex_basis(px(300.)).debug_selector(|| "subagent-default-text".into())
    });
    let mut anchor = div().relative().flex().flex_col().min_w_0().max_w_full();
    anchor.style().flex_grow = Some(1.);
    if disabled {
        return row.child(anchor.child(trigger.opacity(0.5)));
    }

    // The open menu and its focus belong to this instance, not the shared draft.
    let picker = window.use_keyed_state("subagent-default-picker", cx, |_, cx| Picker {
        focus: cx.focus_handle(),
        active: None,
        scroll: ScrollHandle::new(),
        held: None,
    });
    let state = picker.read(cx);
    let focus = state.focus.clone();
    let scroll = state.scroll.clone();
    let active = state.active;
    let held = state.held.clone();
    let mut choices = vec![Choice {
        heading: None,
        label: inherit.to_owned(),
        route: None,
    }];
    let (mut groups, unavailable) = candidate_groups(&models.default_candidates);
    if !unavailable.is_empty() {
        groups.push((
            String::new(),
            copy(locale, "subagentModelSelectionUnavailableGroup").into(),
            unavailable,
        ));
    }
    for (_, heading, rows) in groups {
        for (index, item) in rows.into_iter().enumerate() {
            choices.push(Choice {
                heading: (index == 0).then(|| heading.clone()),
                label: if item.available {
                    item.model_name.clone()
                } else {
                    format!("{}/{}", item.provider, item.model)
                },
                route: Some(item.key.clone()),
            });
        }
    }
    let failed = models.catalog_status == CatalogStatus::Error;
    let loading = models.catalog_status == CatalogStatus::Loading;
    let retry_shown = failed || loading || held.is_some();
    let busy = loading || held.is_some();
    let message = if failed || held.is_some() {
        "subagentModelSelectionLoadFailed"
    } else {
        "subagentModelSelectionLoading"
    };
    if let Some(held) = held {
        choices = held;
    }
    let selected = choices
        .iter()
        .position(|item| item.route.as_deref() == selected.map(|r| r.key.as_str()))
        .unwrap_or(0);
    let mut headings = 0;
    let indices: Vec<_> = choices
        .iter()
        .enumerate()
        .map(|(ix, item)| {
            headings += usize::from(item.heading.is_some());
            ix + headings
        })
        .collect();
    // The row's place among the menu's children, headings included.
    let retry_child = choices.len() + headings;
    let popup = active.map(|active| {
        let mut menu = div()
            .id("subagent-default-menu")
            .occlude()
            .menu_card()
            .w(px(320.).min((window.viewport_size().width - px(24.)).max(px(0.))))
            .max_h(px(280.).min((window.viewport_size().height - px(24.)).max(px(0.))))
            .overflow_y_scroll()
            .track_scroll(&scroll)
            .backdrop_filter(px(40.0), 1.5)
            .bg(p.menu_surface_fill)
            .shadow(cx.theme().elevation_panel(p.alias_border_l3))
            .text_color(p.alias_label_primary);
        for (index, choice) in choices.iter().enumerate() {
            if let Some(heading) = &choice.heading {
                menu = menu.child(
                    div()
                        .menu_label()
                        .truncate()
                        .text_color(p.alias_label_tertiary)
                        .child(heading.clone()),
                );
            }
            let select = dispatch.clone();
            let route = choice.route.clone();
            let handle = picker.clone();
            menu = menu.child(
                div()
                    .id(("subagent-default-choice", index))
                    .menu_row()
                    .cursor_pointer()
                    .when(active == index, |row| row.bg(p.alias_interactive_bg_hover))
                    .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(move |_, window, cx| {
                        handle.update(cx, |state, cx| {
                            state.active = None;
                            cx.notify();
                        });
                        select(Gesture::SelectDefault(route.clone()), window, cx);
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(choice.label.clone()),
                    )
                    .when(index == selected, |row| {
                        row.child(icon("check-outline").size(14.))
                    }),
            );
        }
        if retry_shown {
            let handle = picker.clone();
            let before = choices.clone();
            let retry = dispatch.clone();
            menu = menu.child(
                retry_row(
                    "subagent-catalog-retry",
                    copy(locale, message),
                    copy(locale, "subagentModelSelectionRetry"),
                    busy,
                    cx,
                )
                .when(active == choices.len(), |row| row.bg(p.alias_interactive_bg_hover))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(move |_, window, cx| {
                    if !busy {
                        retry_catalog(&handle, before.clone(), &retry, window, cx);
                    }
                }),
            );
        }
        let close = picker.clone();
        let menu = menu.on_mouse_down_out(move |_, _, cx| {
            close.update(cx, |state, cx| {
                state.active = None;
                cx.notify();
            });
        });
        div().absolute().top(px(40.)).right_0().child(
            gpui::deferred(
                gpui::anchored()
                    .anchor(gpui::Corner::TopRight)
                    .snap_to_window_with_margin(px(12.))
                    .child(menu),
            )
            .with_priority(1100),
        )
    });
    let open = picker.clone();
    let selected_row = indices[selected];
    let select = dispatch.clone();
    let trigger = trigger
        .id("subagent-default-model")
        .track_focus(&focus)
        .tab_index(0)
        .focus_ring(cx)
        .cursor_pointer()
        .hover(move |style| style.bg(p.alias_interactive_bg_hover))
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            focus.focus(window);
            open.update(cx, |state, cx| {
                state.active = active.is_none().then_some(selected);
                state.scroll.scroll_to_item(selected_row);
                cx.notify();
            });
            cx.stop_propagation();
        })
        .on_key_down(move |event, window, cx| {
            let key = event.keystroke.key.as_str();
            let last = choices.len() - 1 + usize::from(retry_shown);
            let current = active.unwrap_or(selected).min(last);
            let mut pick = false;
            let next = match key {
                "up" => Some(current.saturating_sub(1)),
                "down" => Some((current + 1).min(last)),
                "home" => Some(0),
                "end" => Some(last),
                "escape" | "tab" if active.is_some() => None,
                "enter" | "space" if !event.is_held => {
                    pick = active.is_some();
                    // Retry keeps the menu open.
                    if pick { (current == choices.len()).then_some(current) } else { Some(selected) }
                }
                _ => return,
            };
            if key != "tab" {
                cx.stop_propagation();
            }
            picker.update(cx, |state, cx| {
                state.active = next;
                if let Some(ix) = next {
                    state.scroll.scroll_to_item(indices.get(ix).copied().unwrap_or(retry_child));
                }
                cx.notify();
            });
            if pick && let Some(choice) = choices.get(current) {
                select(Gesture::SelectDefault(choice.route.clone()), window, cx);
            } else if pick && !busy {
                retry_catalog(&picker, choices.clone(), &select, window, cx);
            }
        });
    row.child(anchor.child(trigger).children(popup))
}
