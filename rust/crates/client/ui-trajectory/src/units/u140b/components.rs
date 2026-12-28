//! Native GPUI presentation for the standalone trajectory ledger components.
//!
//! The React oracle splits these rows into tiny function components. In Rust
//! the pure rows are render functions over the already-projected model, while
//! the toolbar is a small GPUI entity because its search field owns focus and
//! keyboard interaction state. No browser or JavaScript runtime is involved.

use std::rc::Rc;

use dsh_client_ui_primitives::units::u146c::{
    TextInput, TextInputEvent, text_input_mouse_handlers,
};
use dsh_ui_prelude::gpui::prelude::*;
use dsh_ui_prelude::gpui::{
    self, AnyElement, App, Context, Entity, Render, SharedString, Subscription, Window, div, px,
};
use dsh_ui_prelude::{ActiveTheme, components::hairline, icon};

use crate::units::u132a::{
    TrajectoryCellKind, TrajectoryCellProps, Translator, format_elapsed_seconds,
};

use super::style;

/// Plain callback used by the native toolbar controls. The GPUI handle pair
/// is supplied by the dispatching control so hosts can reduce the gesture
/// into owning entities.
pub type UiAction = Rc<dyn Fn(&mut Window, &mut App)>;
/// Boolean toggle callback used by the native toolbar controls.
pub type BoolAction = Rc<dyn Fn(bool, &mut Window, &mut App)>;
/// Search-text callback used by the native toolbar controls.
pub type TextAction = Rc<dyn Fn(String, &mut Window, &mut App)>;

fn metric_text(value: Option<f64>) -> String {
    match value {
        Some(value) if value.is_finite() && value.fract() == 0.0 => {
            format!("{}", value as i64)
        }
        Some(value) if value.is_finite() => value.to_string(),
        _ => String::new(),
    }
}

fn kind_label_key(kind: TrajectoryCellKind) -> &'static str {
    match kind {
        TrajectoryCellKind::System => "kind.system",
        TrajectoryCellKind::User => "kind.user",
        TrajectoryCellKind::Context => "kind.context",
        TrajectoryCellKind::Compacted => "kind.compacted",
        TrajectoryCellKind::Message => "kind.message",
        TrajectoryCellKind::Tool => "kind.tool",
        TrajectoryCellKind::Subtool => "kind.sub",
    }
}

/// Render one trajectory step cell (`TrajectoryCell.tsx`).
///
/// The legacy React component accepted arbitrary HTML attributes through a
/// rest spread. In the native seam those attributes are presentation concerns
/// of the caller; the complete record model and every visible row feature are
/// represented here.
pub fn trajectory_cell(cell: &TrajectoryCellProps, t: Translator, cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    let typography = &cx.theme().typography;
    let selected = cell.selected;
    let (tag_color, tag_background) = style::tag_colors(cell.kind, &p);
    let metrics = cell.kind == TrajectoryCellKind::Message;
    let mut trailing = div()
        .flex_none()
        .flex()
        .items_center()
        .justify_end()
        .w(px(style::cell::TRAILING_WIDTH))
        .gap(px(style::cell::COLUMN_GAP))
        .min_w_0();
    if metrics {
        for value in [cell.input, cell.output, cell.think] {
            trailing = trailing.child(
                div()
                    .flex_none()
                    .w(px(style::cell::COLUMN_WIDTH))
                    .text_size(px(style::cell::FONT_SIZE))
                    .line_height(px(style::cell::LINE_HEIGHT))
                    .text_color(p.alias_label_tertiary)
                    .whitespace_nowrap()
                    .child(metric_text(value)),
            );
        }
    }
    trailing = trailing.child(
        div()
            .flex_none()
            .w(px(style::cell::COLUMN_WIDTH))
            .text_size(px(style::cell::FONT_SIZE))
            .line_height(px(style::cell::LINE_HEIGHT))
            .text_color(p.alias_label_tertiary)
            .whitespace_nowrap()
            .child(format_elapsed_seconds(cell.time_seconds, &t)),
    );

    let mut root = div()
        .flex()
        .items_center()
        .h(px(style::cell::HEIGHT))
        .pl(px(if cell.kind == TrajectoryCellKind::Subtool {
            style::cell::SUBTOOL_PADDING_LEFT
        } else {
            style::cell::PADDING_LEFT
        }))
        .pr(px(style::cell::PADDING_RIGHT))
        .gap(px(style::cell::GAP))
        .rounded(px(12.0))
        .border(px(if selected {
            style::cell::SELECTED_BORDER
        } else {
            style::cell::BORDER
        }))
        .border_color(if selected {
            p.alias_state_business_primary
        } else {
            p.alias_border_l4
        })
        .bg(p.alias_bg_layer_3)
        .min_w_0()
        .font_family(typography.text_family.clone())
        .child(
            div()
                .flex_none()
                .w(px(style::cell::INDEX_WIDTH))
                .text_size(px(style::cell::FONT_SIZE))
                .line_height(px(style::cell::LINE_HEIGHT))
                .text_color(p.alias_label_tertiary)
                .child(format!("#{}", cell.index)),
        )
        .child(
            div()
                .flex_none()
                .w(px(style::cell::TAG_SLOT_WIDTH))
                .flex()
                .items_center()
                .min_w_0()
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .h(px(style::cell::TAG_HEIGHT))
                        .max_w_full()
                        .px(px(style::cell::TAG_PADDING_X))
                        .rounded(px(4.0))
                        .bg(tag_background)
                        .text_color(tag_color)
                        .text_size(px(style::cell::FONT_SIZE))
                        .line_height(px(style::cell::LINE_HEIGHT))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .whitespace_nowrap()
                        .child(t.t(kind_label_key(cell.kind), &[])),
                ),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_size(px(style::cell::FONT_SIZE))
                .line_height(px(style::cell::LINE_HEIGHT))
                .text_color(p.alias_label_primary)
                .child(cell.text.clone()),
        )
        .child(trailing);
    if cell.kind == TrajectoryCellKind::Subtool {
        root = root.pl(px(style::cell::SUBTOOL_PADDING_LEFT));
    }
    root.into_any_element()
}

/// Render a Message/Step group header (`TrajectoryGroupHeader.tsx`).
pub fn trajectory_group_header(
    title: impl Into<String>,
    description: Option<&str>,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let mut row = div()
        .flex()
        .items_center()
        .h(px(style::group::HEIGHT))
        .px(px(style::group::PADDING_X))
        .gap(px(style::group::GAP))
        .min_w_0()
        .font_family(cx.theme().typography.text_family.clone())
        .child(
            div()
                .flex_none()
                .text_size(px(style::group::FONT_SIZE))
                .line_height(px(style::group::LINE_HEIGHT))
                .text_color(p.alias_label_primary)
                .child(title.into()),
        );
    if let Some(description) = description.filter(|value| !value.is_empty()) {
        row = row.child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_size(px(style::group::FONT_SIZE))
                .line_height(px(style::group::LINE_HEIGHT))
                .text_color(p.alias_label_tertiary)
                .child(description.to_string()),
        );
    }
    row.into_any_element()
}

/// Render the sticky turn header row (`TrajectoryTurnHeader.tsx`).
pub fn trajectory_turn_header(turn: u32, t: Translator, cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    let typography = &cx.theme().typography;
    let turn_text = turn.to_string();
    div()
        .w_full()
        .h(px(style::turn::HEADER_HEIGHT))
        .bg(p.alias_button_ghost_active_fill)
        .font_family(typography.text_family.clone())
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .w_full()
                .max_w(px(style::turn::CONTENT_WIDTH))
                .h_full()
                .mx_auto()
                .px(px(style::turn::INNER_PADDING_X))
                .child(
                    div()
                        .flex_none()
                        .text_size(px(style::turn::FONT_SIZE))
                        .line_height(px(style::turn::LINE_HEIGHT))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(p.alias_label_primary)
                        .child(t.t("turn.label", &[("turn", turn_text.as_str())])),
                )
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .w(px(style::turn::COLUMNS_WIDTH))
                        .gap(px(style::turn::COLUMN_GAP))
                        .mr(px(style::turn::COLUMNS_MARGIN_RIGHT))
                        .children(
                            [
                                "column.input",
                                "column.output",
                                "column.think",
                                "column.time",
                            ]
                            .into_iter()
                            .map(|key| {
                                div()
                                    .flex_none()
                                    .w(px(style::turn::COLUMN_WIDTH))
                                    .text_size(px(style::turn::FONT_SIZE))
                                    .line_height(px(style::turn::LINE_HEIGHT))
                                    .text_color(p.alias_label_secondary)
                                    .child(t.t(key, &[]))
                                    .into_any_element()
                            }),
                        ),
                ),
        )
        .into_any_element()
}

/// Render one turn section (`TrajectoryTurn.tsx`) from already-rendered body rows.
pub fn trajectory_turn(
    turn: u32,
    t: Translator,
    children: Vec<AnyElement>,
    cx: &App,
) -> AnyElement {
    div()
        .w_full()
        .child(trajectory_turn_header(turn, t, cx))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(style::turn::BODY_GAP))
                .w_full()
                .max_w(px(style::turn::CONTENT_WIDTH))
                .mx_auto()
                .pt(px(style::turn::BODY_PADDING_TOP))
                .px(px(style::turn::BODY_PADDING_X))
                .pb(px(style::turn::BODY_PADDING_BOTTOM))
                .children(children),
        )
        .into_any_element()
}

/// Injected state and callbacks for the sticky trajectory toolbar.
#[derive(Clone)]
pub struct TrajectoryToolbarProps {
    pub actual_duration: bool,
    pub on_actual_duration_change: BoolAction,
    pub actual_time: bool,
    pub on_actual_time_change: BoolAction,
    pub all_turns_collapsed: bool,
    pub on_toggle_all_turns: UiAction,
    pub all_assistants_collapsed: bool,
    pub on_toggle_all_assistants: UiAction,
    pub all_sub_calls_collapsed: bool,
    pub on_toggle_all_sub_calls: UiAction,
    pub search_query: String,
    pub on_search_query_change: TextAction,
    pub translator: Translator,
}

/// GPUI entity behind `TrajectoryToolbar.tsx`.
pub struct TrajectoryToolbarView {
    props: TrajectoryToolbarProps,
    /// Created by the first render, which has the window it needs.
    search: Option<(Entity<TextInput>, Subscription)>,
    /// The control under the pointer.
    hovered: Option<&'static str>,
}

impl TrajectoryToolbarView {
    pub fn new(props: TrajectoryToolbarProps, _: &mut Context<Self>) -> Self {
        Self {
            props,
            search: None,
            hovered: None,
        }
    }

    /// Replace the injected snapshot after the owner store changes.
    pub fn update(&mut self, props: TrajectoryToolbarProps, cx: &mut Context<Self>) {
        self.props = props;
        cx.notify();
    }

    fn set_hovered(&mut self, id: &'static str, hovered: bool, cx: &mut Context<Self>) {
        if hovered {
            self.hovered = Some(id);
        } else if self.hovered == Some(id) {
            self.hovered = None;
        } else {
            return;
        }
        cx.notify();
    }

    fn clear_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.props.search_query.clear();
        let report = self.props.on_search_query_change.clone();
        window.defer(cx, move |window, cx| report(String::new(), window, cx));
        cx.notify();
    }

    fn search_input(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<TextInput> {
        if let Some((input, _)) = &self.search {
            return input.clone();
        }
        let query = self.props.search_query.clone();
        let input = cx.new(|cx| TextInput::new(&query, style::toolbar::FONT_SIZE, window, cx));
        let changes = cx.subscribe_in(&input, window, |view, input, event, window, cx| {
            if *event != TextInputEvent::Changed {
                cx.notify();
                return;
            }
            let next = input.read(cx).value().to_owned();
            if next == view.props.search_query {
                return;
            }
            view.props.search_query.clone_from(&next);
            // The owner answers by updating this view.
            let report = view.props.on_search_query_change.clone();
            window.defer(cx, move |window, cx| report(next, window, cx));
            cx.notify();
        });
        self.search = Some((input.clone(), changes));
        input
    }
}

struct TextTooltip(SharedString);

impl Render for TextTooltip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        div()
            .max_w(px(360.0))
            .px(px(8.0))
            .py(px(4.0))
            .rounded(px(6.0))
            .bg(p.alias_tooltip_bg)
            .text_color(p.alias_tooltip_label)
            .text_size(px(12.0))
            .line_height(px(18.0))
            .child(self.0.clone())
    }
}

fn text_tooltip(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> gpui::AnyView {
    let text = text.into();
    move |_, cx| cx.new(|_| TextTooltip(text.clone())).into()
}

struct ToolbarButtonSpec {
    id: &'static str,
    label: String,
    title: String,
    pressed: bool,
    icon: ToolbarButtonIcon,
    action: UiAction,
}

#[derive(Clone, Copy)]
enum ToolbarButtonIcon {
    Clock,
    Text(&'static str),
}

/// The search field's clear button, as Chromium draws it on macOS.
fn clear_mark() -> impl IntoElement {
    gpui::canvas(
        |_, _, _| (),
        |bounds, (), window, _| {
            let at = |x: f32, y: f32| bounds.origin + gpui::point(px(x), px(y));
            for (from, to) in [((2.5, 2.5), (9.5, 9.5)), ((9.5, 2.5), (2.5, 9.5))] {
                let mut path = gpui::PathBuilder::stroke(px(2.0));
                path.move_to(at(from.0, from.1));
                path.line_to(at(to.0, to.1));
                if let Ok(path) = path.build() {
                    window.paint_path(path, gpui::rgb(0x2f5b9e));
                }
            }
        },
    )
    .size_full()
}

fn toolbar_button(
    spec: ToolbarButtonSpec,
    hovered: Option<&'static str>,
    cx: &mut Context<TrajectoryToolbarView>,
) -> AnyElement {
    let p = cx.theme().palette;
    let id = spec.id;
    let hovered = hovered == Some(id);
    let color = if spec.pressed || hovered {
        p.alias_label_primary
    } else {
        p.alias_label_tertiary
    };
    let mut button = div()
        .id(spec.id)
        .flex_none()
        .flex()
        .items_center()
        .h(px(style::toolbar::BUTTON_HEIGHT))
        .px(px(if matches!(spec.icon, ToolbarButtonIcon::Clock) {
            style::toolbar::TOGGLE_PADDING_X
        } else {
            style::toolbar::ACTION_PADDING_X
        }))
        .gap(px(style::toolbar::BUTTON_GAP))
        .rounded(px(8.0))
        .text_size(px(style::toolbar::FONT_SIZE))
        .line_height(px(style::toolbar::LINE_HEIGHT))
        .text_color(color)
        .cursor_pointer()
        .when(spec.pressed || hovered, |element| {
            element.bg(p.alias_interactive_bg_hover)
        })
        .on_hover(cx.listener(move |view, hovered: &bool, _, cx| {
            view.set_hovered(id, *hovered, cx);
        }))
        .tooltip(text_tooltip(spec.title));
    match spec.icon {
        ToolbarButtonIcon::Clock => {
            button = button.child(
                icon("clock-outline")
                    .size(style::toolbar::CLOCK_SIZE)
                    .color(color),
            );
        }
        ToolbarButtonIcon::Text(glyph) => {
            button = button.child(
                div()
                    .flex_none()
                    .text_size(px(style::toolbar::ACTION_ICON_SIZE))
                    .line_height(px(style::toolbar::ACTION_ICON_SIZE))
                    .font_family(cx.theme().typography.code_family.clone())
                    .text_color(p.alias_label_tertiary)
                    .child(glyph),
            );
        }
    }
    let action = spec.action;
    button
        .child(spec.label)
        .on_click(move |_, window, cx| action(window, cx))
        .into_any_element()
}

impl Render for TrajectoryToolbarView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        let t = self.props.translator;
        let duration_title = if self.props.actual_duration {
            t.t("toolbar.useEqualWidth", &[])
        } else {
            t.t("toolbar.useActualDuration", &[])
        };
        let turns_title = if self.props.all_turns_collapsed {
            t.t("toolbar.expandTurns", &[])
        } else {
            t.t("toolbar.collapseTurns", &[])
        };
        let calls_title = if self.props.all_assistants_collapsed {
            t.t("toolbar.expandCalls", &[])
        } else {
            t.t("toolbar.collapseCalls", &[])
        };
        let sub_calls_title = if self.props.all_sub_calls_collapsed {
            t.t("toolbar.expandSubCalls", &[])
        } else {
            t.t("toolbar.collapseSubCalls", &[])
        };
        let actual_duration = self.props.actual_duration;
        let duration_action = {
            let action = self.props.on_actual_duration_change.clone();
            std::rc::Rc::new(move |window: &mut Window, cx: &mut App| {
                action(!actual_duration, window, cx)
            }) as UiAction
        };
        let turn_glyph = if self.props.all_turns_collapsed {
            '⊞'
        } else {
            '⊟'
        };
        let call_glyph = if self.props.all_assistants_collapsed {
            '⊞'
        } else {
            '⊟'
        };
        let sub_glyph = if self.props.all_sub_calls_collapsed {
            '⊞'
        } else {
            '⊟'
        };
        // The oracle's actual-time switch carries the static `hidden` attribute,
        // so it participates in state but is not rendered even when enabled.
        let _actual_time_hidden_state = self.props.actual_time;
        let _actual_time_change = self.props.on_actual_time_change.clone();

        let hovered = self.hovered;
        let actions = div()
            .flex()
            .flex_none()
            .flex_wrap()
            .min_w_0()
            .items_center()
            .gap(px(style::toolbar::ACTIONS_GAP))
            .child(toolbar_button(
                ToolbarButtonSpec {
                    id: "trajectory-duration-toggle",
                    label: t.t("toolbar.duration", &[]),
                    title: duration_title,
                    pressed: self.props.actual_duration,
                    icon: ToolbarButtonIcon::Clock,
                    action: duration_action,
                },
                hovered,
                cx,
            ))
            .child(toolbar_button(
                ToolbarButtonSpec {
                    id: "trajectory-turns-toggle",
                    label: t.t("toolbar.turns", &[]),
                    title: turns_title,
                    pressed: self.props.all_turns_collapsed,
                    icon: if turn_glyph == '⊞' {
                        ToolbarButtonIcon::Text("⊞")
                    } else {
                        ToolbarButtonIcon::Text("⊟")
                    },
                    action: self.props.on_toggle_all_turns.clone(),
                },
                hovered,
                cx,
            ))
            .child(toolbar_button(
                ToolbarButtonSpec {
                    id: "trajectory-calls-toggle",
                    label: t.t("toolbar.calls", &[]),
                    title: calls_title,
                    pressed: self.props.all_assistants_collapsed,
                    icon: if call_glyph == '⊞' {
                        ToolbarButtonIcon::Text("⊞")
                    } else {
                        ToolbarButtonIcon::Text("⊟")
                    },
                    action: self.props.on_toggle_all_assistants.clone(),
                },
                hovered,
                cx,
            ))
            .child(toolbar_button(
                ToolbarButtonSpec {
                    id: "trajectory-subcalls-toggle",
                    label: t.t("toolbar.subCalls", &[]),
                    title: sub_calls_title,
                    pressed: self.props.all_sub_calls_collapsed,
                    icon: if sub_glyph == '⊞' {
                        ToolbarButtonIcon::Text("⊞")
                    } else {
                        ToolbarButtonIcon::Text("⊟")
                    },
                    action: self.props.on_toggle_all_sub_calls.clone(),
                },
                hovered,
                cx,
            ));

        let placeholder = t.t("toolbar.searchPlaceholder", &[]);
        let input = self.search_input(window, cx);
        let query = self.props.search_query.clone();
        input.update(cx, |input, cx| {
            input.configure(placeholder, false, cx);
            input.set_value(&query, cx);
        });
        let focused = input.read(cx).focus.is_focused(window);
        let focus = input.read(cx).focus.clone();
        let search_hovered = self.hovered == Some("trajectory-search");
        let clearable = !query.is_empty() && (focused || search_hovered);
        let clear = cx.listener(|view, _: &gpui::ClickEvent, window, cx| {
            cx.stop_propagation();
            view.clear_search(window, cx);
        });
        let search = div()
            .id("trajectory-search")
            .on_hover(cx.listener(|view, hovered: &bool, _, cx| {
                view.set_hovered("trajectory-search", *hovered, cx);
            }))
            .on_key_down(cx.listener(|view, event: &gpui::KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" && !view.props.search_query.is_empty() {
                    cx.stop_propagation();
                    view.clear_search(window, cx);
                }
            }))
            .flex()
            .w(px(style::toolbar::SEARCH_WIDTH))
            .min_w(px(style::toolbar::SEARCH_MIN_WIDTH))
            .items_center()
            .h(px(style::toolbar::SEARCH_HEIGHT))
            .ml_auto()
            .px(px(style::toolbar::SEARCH_PADDING_X))
            .gap(px(style::toolbar::SEARCH_GAP))
            .border(hairline())
            .border_color(if focused {
                p.alias_state_business_primary
            } else if search_hovered {
                p.alias_label_caption
            } else {
                p.alias_border_l4
            })
            .rounded(px(8.0))
            .bg(if focused {
                p.alias_bg_layer_1
            } else {
                p.alias_bg_layer_2
            })
            .text_size(px(style::toolbar::FONT_SIZE))
            .line_height(px(style::toolbar::LINE_HEIGHT))
            .cursor_text()
            .child(
                icon("search-outline")
                    .size(style::toolbar::SEARCH_ICON_SIZE)
                    .color(p.alias_label_caption),
            )
            .child(
                text_input_mouse_handlers(div(), input.clone())
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .child(input),
            )
            .when(clearable, |search| {
                search.child(
                    div()
                        .id("trajectory-search-clear")
                        .flex_none()
                        .size(px(12.0))
                        .cursor_pointer()
                        .child(clear_mark())
                        .on_click(clear),
                )
            })
            .on_click(move |_, window, _| window.focus(&focus));

        div()
            .debug_selector(|| "trajectory-toolbar".into())
            .w_full()
            .flex_none()
            .min_h(px(style::toolbar::HEIGHT))
            .border_b(hairline())
            .border_color(p.alias_border_l2)
            .bg(p.alias_bg_layer_1)
            .font_family(cx.theme().typography.text_family.clone())
            .child(
                div()
                    .flex()
                    .items_center()
                    .w_full()
                    .min_h(px(style::toolbar::HEIGHT))
                    .flex_wrap()
                    .py(px(style::toolbar::INNER_PADDING_Y))
                    .px(px(style::toolbar::INNER_PADDING_X))
                    .gap_y(px(style::toolbar::INNER_ROW_GAP))
                    .gap_x(px(style::toolbar::INNER_COLUMN_GAP))
                    .child(actions)
                    .child(search),
            )
    }
}

/// Scrollable ledger lane inside [`trajectory_view_root`]. GPUI painting order
/// supplies the stacking behavior the CSS expresses with `z-index` and
/// `isolation`; geometry and clipping are exact.
pub fn trajectory_ledger(children: Vec<AnyElement>, _cx: &App) -> AnyElement {
    div()
        .relative()
        .flex()
        .flex_1()
        .min_h_0()
        .min_w_0()
        .overflow_hidden()
        .children(children)
        .into_any_element()
}

/// `calc(var(--dsh-composer-height, 152px) + 16px)` from `views.module.css`.
pub fn trajectory_bottom_clearance(composer_height: Option<f32>) -> f32 {
    composer_height.unwrap_or(style::view::DEFAULT_COMPOSER_HEIGHT)
        + style::view::BOTTOM_CLEARANCE_EXTRA
}

/// Full-bleed host for the trajectory ledger (`views.module.css`). The native
/// shell supplies scroll and composer clearance at the integration boundary;
/// this primitive pins the exact background, text colour, clipping and column
/// structure owned by the stylesheet.
pub fn trajectory_view_root(children: Vec<AnyElement>, cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    div()
        .flex()
        .flex_col()
        .overflow_hidden()
        .size_full()
        .min_h_0()
        .w_full()
        .text_color(p.alias_label_primary)
        .bg(p.alias_bg_layer_1)
        .font_family(cx.theme().typography.text_family.clone())
        .children(children)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metrics_use_react_number_formatting() {
        assert_eq!(metric_text(Some(1024.0)), "1024");
        assert_eq!(metric_text(Some(1.5)), "1.5");
        assert_eq!(metric_text(None), "");
    }

    #[test]
    fn kind_keys_match_the_oracle() {
        assert_eq!(kind_label_key(TrajectoryCellKind::Subtool), "kind.sub");
        assert_eq!(
            kind_label_key(TrajectoryCellKind::Compacted),
            "kind.compacted"
        );
    }
}
