//! GPUI projection of the Subagent settings card's React structure and CSS geometry.

use std::cell::Cell;
use std::collections::BTreeMap;

use dsh_ui_prelude::components::switch_visual;
use dsh_ui_prelude::gpui::{AnyElement, App, Div, FontWeight, Window, prelude::*};
use dsh_ui_prelude::metrics::radius;
use dsh_ui_prelude::{ActiveTheme, FocusRing, Locale, div, icon, px};

use super::{
    CatalogStatus, Dispatch, Gesture, Input, InputSpec, LimitField, SubagentLimitsCardState,
    SubagentModelCandidate, SubagentModelSelectionCardState, action_button, copy,
    subagent_card_shell,
};

thread_local! {
    static HELP_OPEN: Cell<[bool; 2]> = const { Cell::new([false, false]) };
}

fn help_index(field: LimitField) -> usize {
    match field {
        LimitField::MaxDepth => 0,
        LimitField::MaxActiveSubagents => 1,
    }
}

fn help_open(field: LimitField) -> bool {
    HELP_OPEN.with(|open| open.get()[help_index(field)])
}

fn toggle_help(field: LimitField, window: &mut Window) {
    HELP_OPEN.with(|open| {
        let mut value = open.get();
        let index = help_index(field);
        value[index] = !value[index];
        open.set(value);
    });
    window.refresh();
}

fn neutral_tag(label: &'static str, cx: &App) -> Div {
    let p = cx.theme().palette;
    div()
        .flex()
        .flex_none()
        .items_center()
        .rounded(px(radius::PILL))
        .px(px(8.0))
        .py(px(1.0))
        .bg(p.alias_bg_module_platform)
        .text_size(px(11.0))
        .line_height(px(17.0))
        .font_weight(FontWeight::MEDIUM)
        .whitespace_nowrap()
        .text_color(p.alias_label_secondary)
        .child(label)
}

fn help_button(field: LimitField, cx: &App) -> dsh_ui_prelude::gpui::Stateful<Div> {
    let p = cx.theme().palette;
    let open = help_open(field);
    div()
        .id(dsh_ui_prelude::gpui::ElementId::Name(
            format!("{}-help-button", field.input_id()).into(),
        ))
        .debug_selector(move || format!("{}-help-button", field.input_id()))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(24.0))
        .rounded(px(radius::SM))
        .text_color(if open {
            p.alias_label_secondary
        } else {
            p.alias_label_tertiary
        })
        .hover(move |style| style.text_color(p.alias_label_secondary))
        .cursor_pointer()
        .focusable()
        .tab_index(0)
        .focus_ring(cx)
        .on_click(move |_, window, _| toggle_help(field, window))
        .on_key_down(move |event, window, cx| {
            if !event.is_held && matches!(event.keystroke.key.as_str(), "enter" | "space") {
                cx.stop_propagation();
                toggle_help(field, window);
            }
        })
        .child(icon("info-outline").size(12.0))
}

fn depth_help_content(locale: Locale, cx: &App) -> Div {
    let p = cx.theme().palette;
    let row = |value: &'static str, text: &'static str, first: bool| {
        let cell = div()
            .flex()
            .items_start()
            .py(px(6.0))
            .when(!first, |row| {
                row.border_t(px(0.5)).border_color(p.alias_border_l2)
            })
            .child(
                div()
                    .flex_none()
                    .w(px(32.0))
                    .pr(px(8.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.alias_label_primary)
                    .child(value),
            )
            .child(div().flex_1().min_w_0().child(text));
        cell
    };
    div()
        .flex()
        .flex_col()
        .child(div().child(copy(locale, "subagentDepthHelp")))
        .child(
            div()
                .w_full()
                .my(px(8.0))
                .border_y(px(0.5))
                .border_color(p.alias_border_l2)
                .flex()
                .flex_col()
                .child(row("0", copy(locale, "subagentDepthZero"), true))
                .child(row("1", copy(locale, "subagentDepthOne"), false)),
        )
        .child(div().child(copy(locale, "subagentDepthOverride")))
}

fn capacity_help_content(locale: Locale) -> Div {
    div().child(copy(locale, "subagentCapacityHelp"))
}

fn field_help_content(field: LimitField, locale: Locale, cx: &App) -> Div {
    match field {
        LimitField::MaxDepth => depth_help_content(locale, cx),
        LimitField::MaxActiveSubagents => capacity_help_content(locale),
    }
}

fn render_limit_field(
    field: LimitField,
    state: &super::LimitFieldState,
    limits: &SubagentLimitsCardState,
    shell_saving: bool,
    locale: Locale,
    input: &impl Input,
    dispatch: &Dispatch,
    window: &mut Window,
    cx: &mut App,
) -> (Div, Div) {
    let p = cx.theme().palette;
    let (label_key, help_label_key, invalid_key) = match field {
        LimitField::MaxDepth => (
            "subagentMaxDepth",
            "subagentDepthHelpLabel",
            "subagentDepthInvalid",
        ),
        LimitField::MaxActiveSubagents => (
            "subagentMaxActive",
            "subagentCapacityHelpLabel",
            "subagentCapacityInvalid",
        ),
    };
    let label = copy(locale, label_key);
    let disabled = !limits.writable || shell_saving;

    let label_group = div()
        .flex()
        .items_center()
        .gap(px(4.0))
        .flex_auto()
        .min_w_0()
        .child(
            div()
                .min_w_0()
                .text_size(px(13.0))
                .line_height(px(19.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.alias_label_primary)
                .child(label),
        )
        .child(help_button(field, cx));

    // Long labels leave no room beside them in a narrow column.
    let mut head = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_x(px(8.0))
        .gap_y(px(2.0))
        .child(label_group);
    if state.overridden {
        let reset_label = copy(locale, "reset");
        let reset_body = div()
            .flex_none()
            .text_size(px(12.0))
            .line_height(px(18.0))
            .text_color(p.alias_label_secondary)
            .when(!disabled, |button| {
                button.hover(move |style| style.text_color(p.alias_label_primary))
            })
            .child(reset_label);
        let reset: AnyElement = if disabled {
            reset_body.into_any_element()
        } else {
            action_button(
                ("subagent-settings-reset", help_index(field)),
                reset_body,
                Gesture::ResetLimit(field),
                dispatch,
                cx,
            )
            .into_any_element()
        };
        head = head.child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(8.0))
                .child(neutral_tag(copy(locale, "overridden"), cx))
                .child(reset),
        );
    }

    let control = input.render(
        InputSpec {
            field,
            id: field.input_id(),
            label,
            description: copy(locale, help_label_key),
            text: &state.text,
            writable: !disabled,
            invalid: state.invalid,
            border: if state.invalid {
                p.alias_state_error_primary
            } else {
                p.alias_border_l4
            },
            focused_border: p.alias_state_business_primary,
            fill: p.alias_bg_layer_3,
            ink: if disabled {
                p.alias_label_tertiary
            } else {
                p.alias_label_primary
            },
        },
        dispatch,
        window,
        cx,
    );

    let mut result = div()
        .debug_selector(move || field.input_id().into())
        .flex()
        .flex_col()
        .gap(px(6.0))
        .pb(px(12.0))
        .child(control);
    if state.invalid {
        result = result.child(
            div()
                .text_size(px(12.0))
                .line_height(px(18.0))
                .text_color(p.alias_state_error_primary)
                .child(copy(locale, invalid_key)),
        );
    }
    if help_open(field) {
        result = result.child(
            div()
                .flex()
                .flex_col()
                .debug_selector(move || format!("{}-help", field.input_id()))
                .pt(px(10.0))
                .text_size(px(12.0))
                .line_height(px(19.2))
                .text_color(p.alias_label_secondary)
                .child(field_help_content(field, locale, cx)),
        );
    }
    (head.pt(px(12.0)).pb(px(6.0)), result)
}

fn render_limits_section(
    limits: &SubagentLimitsCardState,
    shell_saving: bool,
    locale: Locale,
    input: &impl Input,
    dispatch: &Dispatch,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let p = cx.theme().palette;
    // Beside each other, the fields share a row for their labels, so that both
    // inputs start at the same height when only one label takes two lines.
    let columns: i16 = if window.viewport_size().width < px(600.0) { 1 } else { 2 };
    let mut grid = div().grid().grid_cols(columns as u16).gap_x(px(16.0));
    for (place, (field, state)) in [
        (LimitField::MaxDepth, &limits.max_depth),
        (LimitField::MaxActiveSubagents, &limits.max_active_subagents),
    ]
    .into_iter()
    .enumerate()
    {
        let (label, control) = render_limit_field(
            field,
            state,
            limits,
            shell_saving,
            locale,
            input,
            dispatch,
            window,
            cx,
        );
        let (column, row) = (place as i16 % columns + 1, place as i16 / columns * 2 + 1);
        grid = grid
            .child(
                div()
                    .col_start(column)
                    .row_start(row)
                    .flex()
                    .flex_col()
                    .justify_end()
                    .min_w_0()
                    .child(label),
            )
            .child(control.col_start(column).row_start(row + 1).min_w_0());
    }
    div()
        .flex()
        .flex_col()
        .min_w_0()
        .py(px(16.0))
        .child(
            div()
                .text_size(px(13.0))
                .line_height(px(19.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.alias_label_primary)
                .child(copy(locale, "subagentLimitsTitle")),
        )
        .child(grid)
}

fn checkbox_visual(selected: bool, disabled: bool, cx: &App) -> Div {
    let p = cx.theme().palette;
    let mut mark = div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(16.0))
        .rounded(px(4.0))
        .border(px(1.0))
        .border_color(if selected {
            p.alias_state_business_primary
        } else {
            p.alias_border_l3
        })
        .bg(if selected {
            p.alias_state_business_primary
        } else {
            p.alias_bg_layer_1
        });
    if selected {
        mark = mark.child(
            icon("check-outline")
                .size(12.0)
                .color(p.alias_label_primary_foreground),
        );
    }
    if disabled {
        mark = mark.opacity(0.5);
    }
    mark
}

fn render_model_row(
    index: usize,
    candidate: &SubagentModelCandidate,
    disabled: bool,
    locale: Locale,
    dispatch: &Dispatch,
    cx: &mut App,
) -> AnyElement {
    let p = cx.theme().palette;
    let row_disabled = disabled;
    let mut row = div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .min_w_0()
        .p(px(6.0))
        .rounded(px(radius::MD))
        .child(checkbox_visual(candidate.selected, row_disabled, cx))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_size(px(13.0))
                        .line_height(px(19.5))
                        .text_color(p.alias_label_primary)
                        .child(candidate.model_name.clone()),
                )
                .child(
                    div()
                        .mt(px(2.0))
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_size(px(11.0))
                        .line_height(px(16.5))
                        .text_color(p.alias_label_tertiary)
                        .child(format!(
                            "{} · {}/{}",
                            candidate.provider_name, candidate.provider, candidate.model
                        )),
                ),
        );
    if !candidate.available {
        row = row.child(
            div()
                .flex_none()
                .text_size(px(11.0))
                .line_height(px(16.5))
                .text_color(p.alias_label_tertiary)
                .child(copy(locale, "subagentModelSelectionUnavailable")),
        );
    }
    if row_disabled {
        row.into_any_element()
    } else {
        action_button(
            ("subagent-model-row", index),
            row.cursor_pointer(),
            Gesture::ToggleModel(candidate.key.clone()),
            dispatch,
            cx,
        )
        .into_any_element()
    }
}

pub(super) fn candidate_groups<'a>(
    candidates: &'a [SubagentModelCandidate],
) -> (
    Vec<(String, String, Vec<&'a SubagentModelCandidate>)>,
    Vec<&'a SubagentModelCandidate>,
) {
    let mut positions = BTreeMap::<String, usize>::new();
    let mut available = Vec::new();
    let mut unavailable = Vec::new();
    for candidate in candidates {
        if !candidate.available {
            unavailable.push(candidate);
            continue;
        }
        let position = match positions.get(&candidate.provider) {
            Some(position) => *position,
            None => {
                let position = available.len();
                positions.insert(candidate.provider.clone(), position);
                available.push((
                    candidate.provider.clone(),
                    candidate.provider_name.clone(),
                    Vec::new(),
                ));
                position
            }
        };
        available[position].2.push(candidate);
    }
    (available, unavailable)
}

fn render_model_group(
    provider_name: &str,
    rows: Vec<&SubagentModelCandidate>,
    first: bool,
    disabled: bool,
    locale: Locale,
    dispatch: &Dispatch,
    cx: &mut App,
    start_index: usize,
) -> Div {
    let p = cx.theme().palette;
    let mut group = div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .when(!first, |group| {
            group
                .mt(px(4.0))
                .pt(px(10.0))
                .border_t(px(0.5))
                .border_color(p.alias_border_l3)
        })
        .child(
            div()
                .px(px(6.0))
                .text_size(px(11.0))
                .line_height(px(16.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.alias_label_tertiary)
                .child(provider_name.to_owned()),
        );
    for (offset, candidate) in rows.into_iter().enumerate() {
        group = group.child(render_model_row(
            start_index + offset,
            candidate,
            disabled,
            locale,
            dispatch,
            cx,
        ));
    }
    group
}

/// A setting's name with the line that explains it.
pub(super) fn setting_text(name: &'static str, hint: &'static str, cx: &App) -> Div {
    let p = cx.theme().palette;
    div()
        .flex()
        .flex_col()
        .min_w_0()
        .gap(px(4.0))
        .child(
            div()
                .text_size(px(13.0))
                .line_height(px(19.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.alias_label_primary)
                .child(name),
        )
        .child(
            div()
                .text_size(px(12.0))
                .line_height(px(18.0))
                .text_color(p.alias_label_tertiary)
                .child(hint),
        )
}

fn render_models_section(
    models: &SubagentModelSelectionCardState,
    shell_saving: bool,
    locale: Locale,
    dispatch: &Dispatch,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let p = cx.theme().palette;
    let disabled = !models.writable || shell_saving;
    let switch = switch_visual(models.enabled, cx);
    let switch_el: AnyElement = if disabled {
        switch.opacity(0.5).into_any_element()
    } else {
        action_button(
            "subagent-model-selection-toggle",
            switch.cursor_pointer(),
            Gesture::ToggleEnabled,
            dispatch,
            cx,
        )
        .into_any_element()
    };

    let mut section = div()
        .flex()
        .flex_col()
        .min_w_0()
        .py(px(16.0))
        .child(
            div()
                .text_size(px(13.0))
                .line_height(px(19.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.alias_label_primary)
                .child(copy(locale, "subagentModelSelectionTitle")),
        )
        .child(super::default_field::render(models, disabled, locale, dispatch, window, cx));
    let permission = div()
        .debug_selector(|| "subagent-model-permission".into())
        .flex()
        .flex_col()
        .gap(px(6.0))
        .py(px(12.0))
        .child(
            div()
                .flex()
                .items_start()
                .justify_between()
                .gap(px(16.0))
                .child(
                    div()
                        .min_w_0()
                        .text_size(px(13.0))
                        .line_height(px(19.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.alias_label_primary)
                        .child(copy(locale, "subagentModelSelectionToggle")),
                )
                .child(
                    div()
                        .debug_selector(|| "subagent-model-switch".into())
                        .flex_none()
                        .child(switch_el),
                ),
        )
        .child(
            div()
                .text_size(px(12.0))
                .line_height(px(18.0))
                .text_color(p.alias_label_tertiary)
                .child(copy(
                    locale,
                    if models.enabled {
                        "subagentModelSelectionChoose"
                    } else {
                        "subagentModelSelectionOff"
                    },
                )),
        );

    let feedback = {
        let mut selection = div().flex().flex_col().gap(px(10.0));
        // With choices to show, a later read doesn't push them down a line.
        if models.catalog_status == CatalogStatus::Loading && models.candidates.is_empty() {
            selection = selection.child(
                div()
                    .text_size(px(12.0))
                    .line_height(px(18.0))
                    .text_color(p.alias_label_tertiary)
                    .child(copy(locale, "subagentModelSelectionLoading")),
            );
        }
        // A menu that cannot be opened has no row for this.
        if models.catalog_status == CatalogStatus::Error && disabled {
            let retry_body = div()
                .text_size(px(12.0))
                .line_height(px(18.0))
                .text_color(p.alias_brand_primary)
                .child(copy(locale, "subagentModelSelectionRetry"));
            let retry: AnyElement = if shell_saving {
                retry_body.into_any_element()
            } else {
                action_button(
                    "subagent-catalog-retry",
                    retry_body.cursor_pointer(),
                    Gesture::RetryCatalog,
                    dispatch,
                    cx,
                )
                .into_any_element()
            };
            selection = selection.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .text_size(px(12.0))
                    .line_height(px(18.0))
                    .text_color(p.alias_state_error_primary)
                    .child(div().child(copy(locale, "subagentModelSelectionLoadFailed")))
                    .child(retry),
            );
        }
        if models.catalog_partial {
            selection = selection.child(
                div()
                    .text_size(px(12.0))
                    .line_height(px(18.0))
                    .text_color(p.alias_label_tertiary)
                    .child(copy(locale, "subagentModelSelectionPartial")),
            );
        }
        selection
    };
    if models.enabled {
        section = section.child(permission);
        let mut selection = feedback;
        if !models.candidates.is_empty() {
            let mut list = div()
                .id("subagent-model-selection-models")
                .debug_selector(|| "subagent-model-selection-models".into())
                .flex()
                .flex_col()
                .gap(px(6.0))
                .min_w_0()
                .max_h(px(280.0))
                .p(px(10.0))
                // Room under the legend, which covers the top border.
                .pt(px(16.0))
                .overflow_y_scroll()
                .border(px(0.5))
                .border_color(p.alias_border_l4)
                .rounded(px(radius::LG));
            let (available, unavailable) = candidate_groups(&models.candidates);
            let mut row_index = 0;
            let mut first = true;
            for (_, provider_name, rows) in available {
                let count = rows.len();
                list = list.child(render_model_group(
                    &provider_name,
                    rows,
                    first,
                    disabled,
                    locale,
                    dispatch,
                    cx,
                    row_index,
                ));
                row_index += count;
                first = false;
            }
            if !unavailable.is_empty() {
                let count = unavailable.len();
                list = list.child(render_model_group(
                    copy(locale, "subagentModelSelectionUnavailableGroup"),
                    unavailable,
                    first,
                    disabled,
                    locale,
                    dispatch,
                    cx,
                    row_index,
                ));
                row_index += count;
                let _ = row_index;
            }
            // The name of the box stands on its top border and doesn't scroll.
            let legend = div()
                .absolute()
                .top_0()
                .left(px(10.0))
                .debug_selector(|| "subagent-model-legend".into())
                .px(px(4.0))
                .bg(p.alias_bg_layer_1)
                .text_size(px(12.0))
                .line_height(px(18.0))
                .text_color(p.alias_label_secondary)
                .child(copy(locale, "subagentModelSelectionAllowed"));
            selection = selection.child(div().relative().pt(px(9.0)).child(list).child(legend));
        } else if models.catalog_status == CatalogStatus::Ready {
            selection = selection.child(
                div()
                    .text_size(px(12.0))
                    .line_height(px(18.0))
                    .text_color(p.alias_label_tertiary)
                    .child(copy(locale, "subagentModelSelectionEmpty")),
            );
        }
        if models.invalid && models.catalog_status == CatalogStatus::Ready {
            selection = selection.child(
                div()
                    .text_size(px(12.0))
                    .line_height(px(18.0))
                    .text_color(p.alias_state_error_primary)
                    .child(copy(locale, "subagentModelSelectionRequired")),
            );
        }
        section = section.child(selection);
    } else {
        section = section.child(feedback).child(permission);
    }
    if models.conflicted {
        section = section.child(
            div()
                .text_size(px(12.0))
                .line_height(px(18.0))
                .text_color(p.alias_state_error_primary)
                .child(copy(locale, "subagentModelSelectionConflict")),
        );
    }
    section
}

pub(crate) fn render_page(
    limits: &SubagentLimitsCardState,
    models: &SubagentModelSelectionCardState,
    locale: Locale,
    input: &impl Input,
    dispatch: &Dispatch,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let p = cx.theme().palette;
    let shell = subagent_card_shell(limits, models);
    if !shell.available {
        return div()
            .mb(px(12.0))
            .text_size(px(12.0))
            .line_height(px(18.0))
            .text_color(p.alias_label_tertiary)
            .child(copy(locale, "unavailable"));
    }

    let mut form = div().flex().flex_col().w_full();
    if !shell.writable {
        form = form.child(
            div()
                .mb(px(12.0))
                .text_size(px(12.0))
                .line_height(px(18.0))
                .text_color(p.alias_label_tertiary)
                .child(copy(locale, "readOnly")),
        );
    }
    if limits.available {
        form = form.child(render_limits_section(
            limits,
            shell.saving,
            locale,
            input,
            dispatch,
            window,
            cx,
        ));
    }
    if models.available {
        form = form.child(render_models_section(
            models,
            shell.saving,
            locale,
            dispatch,
            window,
            cx,
        ));
    }

    let blocked = !shell.dirty || shell.invalid || shell.saving;
    let mut footer = div().flex().items_center().gap(px(8.0)).pt(px(16.0));
    if shell.failed {
        footer = footer.child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(12.0))
                .line_height(px(18.0))
                .text_color(p.alias_state_error_primary)
                .child(copy(locale, "saveFailed")),
        );
    }
    let save_body = div()
        .px(px(14.0))
        .py(px(5.0))
        .rounded(px(radius::MD))
        .text_size(px(13.0))
        .line_height(px(19.5))
        .border_1()
        .border_color(dsh_ui_prelude::gpui::rgba(0x00000000))
        // A disabled button fades as a whole, so its label keeps its color
        // against the page.
        .bg(
            dsh_ui_prelude::gpui::Hsla::from(p.alias_label_primary).opacity(if blocked {
                0.4
            } else {
                1.0
            }),
        )
        .text_color(p.alias_bg_layer_3)
        .child(copy(locale, if shell.saving { "saving" } else { "save" }));
    let save: AnyElement = if blocked {
        save_body.into_any_element()
    } else {
        action_button(
            "subagent-settings-save",
            save_body.cursor_pointer(),
            Gesture::Save,
            dispatch,
            cx,
        )
        .into_any_element()
    };
    form.child(footer.child(save))
}
