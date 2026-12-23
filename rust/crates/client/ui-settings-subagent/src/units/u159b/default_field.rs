//! The default route is independent of permission to select an explicit model.
use dsh_ui_prelude::gpui::{
    self, App, Div, FocusHandle, MouseButton, ScrollHandle, Window, prelude::*,
};
use dsh_ui_prelude::menu_style::MenuStyle;
use dsh_ui_prelude::{ActiveTheme, FocusRing, Locale, div, icon, metrics::radius, px};

use super::{Dispatch, Gesture, SubagentModelSelectionCardState, copy, view::candidate_groups};

struct Picker {
    focus: FocusHandle,
    active: Option<usize>,
    scroll: ScrollHandle,
}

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
    let trigger = div()
        .flex()
        .items_center()
        .gap(px(8.))
        .max_w_full()
        .h(px(34.))
        .px(px(12.))
        .border(px(0.5))
        .border_color(p.alias_border_l4)
        .rounded(px(radius::MD))
        .bg(p.alias_bg_layer_3)
        .text_color(p.alias_label_primary)
        .child(div().min_w_0().truncate().child(label))
        .child(icon("chevron-down-outline").size(12.));
    let row = div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.))
        .text_size(px(13.))
        .line_height(px(19.5))
        .text_color(p.alias_label_primary)
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(px(6.))
                .py(px(12.))
                .child(div().child(copy(locale, "subagentDefaultModel")))
                .child(
                    div()
                        .text_size(px(12.))
                        .line_height(px(18.))
                        .text_color(p.alias_label_tertiary)
                        .child(copy(locale, "subagentDefaultModelHint")),
                ),
        );
    let anchor = div().relative().min_w_0().max_w(gpui::relative(0.6));
    if disabled {
        return row.child(anchor.child(trigger.opacity(0.5)));
    }

    // The open menu and its focus belong to this instance, not the shared draft.
    let picker = window.use_keyed_state("subagent-default-picker", cx, |_, cx| Picker {
        focus: cx.focus_handle(),
        active: None,
        scroll: ScrollHandle::new(),
    });
    let state = picker.read(cx);
    let focus = state.focus.clone();
    let scroll = state.scroll.clone();
    let active = state.active;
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
            let last = choices.len() - 1;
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
                    (!pick).then_some(selected)
                }
                _ => return,
            };
            if key != "tab" {
                cx.stop_propagation();
            }
            picker.update(cx, |state, cx| {
                state.active = next;
                if let Some(ix) = next {
                    state.scroll.scroll_to_item(indices[ix]);
                }
                cx.notify();
            });
            if pick {
                select(
                    Gesture::SelectDefault(choices[current].route.clone()),
                    window,
                    cx,
                );
            }
        });
    row.child(anchor.child(trigger).children(popup))
}
