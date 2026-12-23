use std::rc::Rc;

use dsh_client_ui_primitives::units::u131b::toast_body;
use dsh_ui_prelude::gpui::prelude::*;
use dsh_ui_prelude::gpui::{self, AnyElement, App, Styled, Window, div, px};
use dsh_ui_prelude::metrics::radius;
use dsh_ui_prelude::{ActiveTheme, FocusRing, icon};

use super::dialog::FeedbackDialogState;
use super::locales::FeedbackCopy;
use super::types::{FeedbackCategory, MessageFeedbackRating};

pub type UiAction = Rc<dyn Fn(&mut Window, &mut App)>;
pub type RatingAction = Rc<dyn Fn(MessageFeedbackRating, &mut Window, &mut App)>;
pub type CategoryAction = Rc<dyn Fn(Option<FeedbackCategory>, &mut Window, &mut App)>;

fn action_button(
    id: &'static str,
    label: &'static str,
    glyph: &'static str,
    _active: bool,
    pending: bool,
    rating: MessageFeedbackRating,
    choose: RatingAction,
    seed: UiAction,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let delta = cx.theme().typography.delta();
    let color = p.alias_label_tertiary;
    let mut element = div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .size(px(28.0 + delta))
        .rounded(px(radius::SM))
        .text_color(color)
        .tooltip(move |_, cx| {
            let label = label.to_owned();
            cx.new(|_| FeedbackTooltip(label)).into()
        })
        .child(icon(glyph).size(16.0 + delta).color(color));
    if pending {
        element = element.cursor_default().opacity(0.4);
    } else {
        let key_choose = choose.clone();
        element = element
            .cursor_pointer()
            .focusable()
            .tab_index(0)
            .focus_ring(cx)
            .hover(move |style| {
                style
                    .bg(p.alias_interactive_bg_hover)
                    .text_color(p.alias_label_secondary)
            })
            .on_click(move |_, window, cx| key_choose(rating, window, cx))
            .on_key_down(move |event, window, cx| {
                if !event.is_held && matches!(event.keystroke.key.as_str(), "enter" | "space") {
                    choose(rating, window, cx);
                    cx.stop_propagation();
                }
            })
            .on_hover(move |hovering, window, cx| {
                if *hovering {
                    seed(window, cx)
                }
            });
    }
    element.into_any_element()
}

struct FeedbackTooltip(String);

impl Render for FeedbackTooltip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        div()
            .px(px(7.0))
            .py(px(3.0))
            .rounded(px(radius::SM))
            .bg(p.alias_tooltip_bg)
            .text_color(p.alias_tooltip_label)
            .text_size(px(13.0))
            .line_height(px(20.0))
            .child(self.0.clone())
    }
}

/// Native message-level Like/Dislike controls. `rating` is the committed
/// rating; unrecorded choices open the dialog while a recorded matching rating retracts.
pub fn message_feedback_actions(
    rating: Option<MessageFeedbackRating>,
    pending: bool,
    failure: Option<String>,
    load_failed: bool,
    copy: FeedbackCopy,
    choose: RatingAction,
    seed: UiAction,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let like_label = if rating == Some(MessageFeedbackRating::Positive) {
        copy.action_like_active
    } else {
        copy.action_like
    };
    let dislike_label = if rating == Some(MessageFeedbackRating::Negative) {
        copy.action_dislike_active
    } else {
        copy.action_dislike
    };
    let mut row = div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .child(action_button(
            "feedback-like",
            like_label,
            if rating == Some(MessageFeedbackRating::Positive) {
                "like-fill"
            } else {
                "like-outline"
            },
            rating == Some(MessageFeedbackRating::Positive),
            pending,
            MessageFeedbackRating::Positive,
            choose.clone(),
            seed.clone(),
            cx,
        ))
        .child(action_button(
            "feedback-dislike",
            dislike_label,
            if rating == Some(MessageFeedbackRating::Negative) {
                "dislike-fill"
            } else {
                "dislike-outline"
            },
            rating == Some(MessageFeedbackRating::Negative),
            pending,
            MessageFeedbackRating::Negative,
            choose,
            seed,
            cx,
        ));
    let notice = failure.or(if load_failed {
        Some(copy.error_load.to_owned())
    } else {
        None
    });
    if let Some(notice) = notice {
        row = row.child(
            div()
                .pl(px(4.0))
                .text_color(p.alias_label_tertiary)
                .text_size(px(13.0))
                .line_height(px(20.0))
                .child(notice),
        );
    }
    row.into_any_element()
}

fn chip(
    category: FeedbackCategory,
    selected: bool,
    disabled: bool,
    copy: FeedbackCopy,
    edit: CategoryAction,
    window: Option<&Window>,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let mut element = div()
        .id(("feedback-category", category as u32))
        .px(px(12.0))
        .h(px(28.0))
        .flex()
        .items_center()
        .rounded(px(radius::SM))
        .text_size(px(13.0))
        .line_height(px(18.0))
        .border(px(0.5))
        .border_color(if selected {
            p.alias_button_primary_fill
        } else {
            p.alias_border_l4
        })
        .text_color(if selected {
            p.alias_label_primary_foreground
        } else {
            p.alias_label_primary
        })
        .bg(if selected {
            p.alias_button_primary_fill
        } else {
            gpui::rgba(0x00000000)
        })
        .child(copy.category(category));
    if !disabled {
        let faded = window.is_some();
        let key_edit = edit.clone();
        element = element
            .cursor_pointer()
            .focusable()
            .tab_index(0)
            .focus_ring(cx)
            .hover(move |style| {
                if selected {
                    style
                        .bg(p.alias_button_primary_fill)
                        .border_color(p.alias_button_primary_fill)
                        .text_color(p.alias_label_primary_foreground)
                } else if faded {
                    style.text_color(p.alias_label_primary)
                } else {
                    style
                        .bg(p.alias_interactive_bg_hover)
                        .text_color(p.alias_label_primary)
                }
            })
            .on_click(move |_, window, cx| key_edit((!selected).then_some(category), window, cx))
            .on_key_down(move |event, window, cx| {
                if !event.is_held && matches!(event.keystroke.key.as_str(), "enter" | "space") {
                    edit((!selected).then_some(category), window, cx);
                    cx.stop_propagation();
                }
            });
        if !selected && let Some(window) = window {
            // `.chip` fades `background-color` over 120 ms.
            element = dsh_ui_prelude::hover_fade::fade_bg(
                element,
                format!("feedback-category-fade-{}", category as u32),
                gpui::transparent_black(),
                p.alias_interactive_bg_hover.into(),
                120,
                window,
            );
        }
    } else {
        element = element.cursor_default().opacity(0.4);
    }
    element.into_any_element()
}

fn toast_lane(content: gpui::Div) -> AnyElement {
    div()
        .absolute()
        .top(px(40.0))
        .left_0()
        .right_0()
        .flex()
        .justify_center()
        .child(content)
        .into_any_element()
}

/// Oracle detail-field chrome. The content seat is static text in the legacy
/// render adapter and the live ComposerInput in the stateful overlay entity.
pub fn feedback_detail_frame(
    content: AnyElement,
    filled: bool,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    let p = cx.theme().palette;
    div()
        .id("feedback-detail")
        .w_full()
        .mt(px(18.0))
        .min_h(px(116.0))
        .max_h(px(280.0))
        .overflow_y_scroll()
        .px(px(14.0))
        .py(px(12.0))
        .border(px(0.5))
        .border_color(p.alias_border_l4)
        .rounded(px(radius::LG))
        .bg(p.alias_bg_layer_1)
        .text_color(if filled {
            p.alias_label_primary
        } else {
            p.alias_label_caption
        })
        .text_size(px(14.0))
        .line_height(px(22.0))
        .child(content)
}

/// Detail chrome with the oracle's focused border and one-pixel business halo.
pub fn feedback_detail_frame_visual(
    content: AnyElement,
    filled: bool,
    focused: bool,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    let p = cx.theme().palette;
    let frame = feedback_detail_frame(content, filled, cx);
    if focused {
        frame
            .border_color(p.alias_border_l3)
            .shadow(vec![gpui::BoxShadow {
                color: p.alias_state_business_primary.into(),
                offset: gpui::point(px(0.0), px(0.0)),
                blur_radius: px(0.0),
                spread_radius: px(1.0),
            }])
    } else {
        frame
    }
}

fn static_detail(state: &FeedbackDialogState, copy: FeedbackCopy, cx: &App) -> AnyElement {
    let detail_text = if state.text.is_empty() {
        copy.dialog_hint.to_owned()
    } else {
        state.text.clone()
    };
    feedback_detail_frame(
        div().child(detail_text).into_any_element(),
        !state.text.is_empty(),
        cx,
    )
    .into_any_element()
}

/// Native overlay presentation for the dialog plus success/failure notices.
/// The failure copy is derived from the durable failure code exactly as the
/// React entry does; the retained parameter is the legacy host override slot.
pub fn feedback_dialog(
    state: &FeedbackDialogState,
    copy: FeedbackCopy,
    edit_category: CategoryAction,
    submit: UiAction,
    dismiss: UiAction,
    failure_override: Option<String>,
    cx: &App,
) -> AnyElement {
    feedback_dialog_with_detail(
        state,
        copy,
        edit_category,
        submit,
        dismiss,
        failure_override,
        None,
        static_detail(state, copy, cx),
        None,
        cx,
    )
}

/// Detail-content variant used by the stateful native overlay. Presentation and
/// interaction chrome remain identical; only the textarea implementation seat changes.
#[allow(clippy::too_many_arguments)]
pub fn feedback_dialog_with_detail(
    state: &FeedbackDialogState,
    copy: FeedbackCopy,
    edit_category: CategoryAction,
    submit: UiAction,
    dismiss: UiAction,
    failure_override: Option<String>,
    close_focus: Option<gpui::FocusHandle>,
    detail: AnyElement,
    window: Option<&Window>,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let failure = failure_override.or_else(|| {
        state
            .failure
            .as_deref()
            .map(|code| copy.failure(code).to_owned())
    });
    let modal_open = state.target.is_some();
    let escape_close = dismiss.clone();
    let mut root = div()
        .absolute()
        .inset_0()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .p(px(24.0));
    if modal_open {
        root = root.on_key_down(move |event, window, cx| {
            if !event.is_held
                && event.keystroke.key == "escape"
                && !event.keystroke.modifiers.shift
                && !event.keystroke.modifiers.control
                && !event.keystroke.modifiers.alt
                && !event.keystroke.modifiers.platform
            {
                escape_close(window, cx);
                cx.stop_propagation();
            }
        });
    }
    let success_toast = (state.toast > 0 && failure.is_none()).then(|| {
        toast_lane(toast_body(
            copy.toast_recorded,
            true,
            None,
            Vec::new(),
            1.0,
            cx,
        ))
    });
    let failure_toast = failure.map(|failure| {
        toast_lane(toast_body(
            failure,
            false,
            Some(
                icon("warning-outline")
                    .size(16.0)
                    .color(p.alias_state_warn_label)
                    .into_any_element(),
            ),
            Vec::new(),
            1.0,
            cx,
        ))
    });
    if state.target.is_some() {
        let categories = FeedbackCategory::ALL
            .into_iter()
            .map(|category| {
                chip(
                    category,
                    state.category == Some(category),
                    state.submitting,
                    copy,
                    edit_category.clone(),
                    window,
                    cx,
                )
            })
            .collect::<Vec<_>>();
        let close = dismiss.clone();
        let key_close = dismiss.clone();
        let mask_close = dismiss.clone();
        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .px(px(24.0))
            .pt(px(22.0))
            .pb(px(12.0))
            .child(
                div()
                    .flex_1()
                    .text_color(p.alias_label_primary)
                    .text_size(px(16.0))
                    .line_height(px(24.0))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .child(copy.dialog_title),
            )
            .child({
                let button = div()
                    .id("feedback-close")
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(28.0))
                    .rounded(px(radius::SM))
                    .cursor_pointer()
                    .focusable()
                    .tab_index(0)
                    .focus_ring(cx)
                    .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                    .on_click(move |_, window, cx| key_close(window, cx))
                    .on_key_down(move |event, window, cx| {
                        if !event.is_held
                            && matches!(event.keystroke.key.as_str(), "enter" | "space" | "escape")
                        {
                            close(window, cx);
                            cx.stop_propagation();
                        }
                    })
                    .child(
                        icon("close-outline")
                            .size(14.0)
                            .color(p.alias_label_secondary),
                    );
                if let Some(focus) = close_focus {
                    button.track_focus(&focus)
                } else {
                    button
                }
            });
        let body = div()
            .flex()
            .flex_col()
            .min_w_0()
            .mt(px(8.0))
            .px(px(24.0))
            .child(div().flex().flex_wrap().gap(px(8.0)).children(categories))
            .child(detail);
        let submit_button = {
            let mut element = div()
                .id("feedback-submit")
                .w_full()
                .h(px(44.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(radius::LG))
                .bg(p.alias_button_primary_fill)
                .text_color(p.alias_label_primary_foreground)
                .text_size(px(14.0))
                .line_height(px(22.0))
                .font_weight(gpui::FontWeight::MEDIUM)
                .child(if state.submitting {
                    copy.submitting
                } else {
                    copy.submit
                });
            if state.submitting {
                element = element.cursor_not_allowed().opacity(0.4);
            } else {
                let key_submit = submit.clone();
                element = element
                    .cursor_pointer()
                    .focusable()
                    .tab_index(0)
                    .focus_ring(cx)
                    .hover(move |style| style.bg(p.alias_button_primary_hover))
                    .on_click(move |_, window, cx| key_submit(window, cx))
                    .on_key_down(move |event, window, cx| {
                        if !event.is_held
                            && matches!(event.keystroke.key.as_str(), "enter" | "space")
                        {
                            submit(window, cx);
                            cx.stop_propagation();
                        }
                    });
            }
            element
        };
        let footer = div()
            .flex()
            .items_center()
            .justify_end()
            .gap(px(8.0))
            .px(px(24.0))
            .child(submit_button);
        root = root
            .child(
                div()
                    .id("feedback-modal-mask")
                    .absolute()
                    .inset_0()
                    .bg(p.alias_bg_mask_1)
                    .on_click(move |_, window, cx| mask_close(window, cx)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .w(px(488.0))
                    .max_w_full()
                    .max_h_full()
                    .gap(px(24.0))
                    .pb(px(24.0))
                    .rounded(px(radius::PANEL))
                    .overflow_hidden()
                    .bg(p.alias_bg_layer_2)
                    .shadow(cx.theme().elevation_prominent(p.alias_border_l3))
                    .text_color(p.alias_label_primary)
                    .child(div().flex().flex_col().w_full().child(header).child(body))
                    .child(footer),
            );
    }
    if let Some(toast) = success_toast {
        root = root.child(toast);
    }
    if let Some(toast) = failure_toast {
        root = root.child(toast);
    }
    root.into_any_element()
}
