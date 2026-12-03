//! The session Feedback dialog the oracle opens from the conversation header
//! `…` menu (`feedbackUi.openSession`): category chips, an optional remark,
//! and `sessionFeedback/record`.

use dsh_ui_prelude::composer::{ComposerInput, Draft};
use dsh_ui_prelude::metrics::radius;
use dsh_ui_prelude::{ActiveTheme, Localize, icon, locale::ns};
use gpui::{
    AnyElement, Context, Entity, Focusable, FontWeight, KeyDownEvent, MouseButton, Window, div,
    prelude::*, px,
};
use serde_json::{Value, json};

use super::Hero;
use super::cards::{ButtonVariant, button};
use crate::transport;

const NS: &str = "feedback";

/// Oracle `CATEGORY_CHIPS` in presentation order.
const CATEGORIES: [&str; 7] = [
    "task-result",
    "instruction-following",
    "product-interaction",
    "service-stability",
    "resource-cost",
    "security-privacy-permission",
    "other",
];

/// One open dialog for the current Session.
pub(super) struct FeedbackDialog {
    session: String,
    category: Option<&'static str>,
    input: Entity<ComposerInput>,
    submitting: bool,
}

impl Hero {
    /// Open the dialog for the current Session (oracle `openSession`).
    pub(super) fn open_feedback(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.turn.session.clone() else {
            return;
        };
        let input = cx.new(|cx| ComposerInput::new(Draft::new(""), cx.t(NS, "dialog.hint"), cx));
        cx.observe(&input, |_, _, cx| cx.notify()).detach();
        window.focus(&input.read(cx).focus_handle(cx));
        self.feedback = Some(FeedbackDialog {
            session,
            category: None,
            input,
            submitting: false,
        });
        crate::diagnostics::set_card_count("feedbackOpen", 1);
        cx.notify();
    }

    fn close_feedback(&mut self, cx: &mut Context<Self>) {
        self.feedback = None;
        crate::diagnostics::set_card_count("feedbackOpen", 0);
        cx.notify();
    }

    fn submit_feedback(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dialog) = self.feedback.as_mut() else {
            return;
        };
        if dialog.submitting {
            return;
        }
        dialog.submitting = true;
        let text = dialog.input.read(cx).draft().text().trim().to_owned();
        let mut request = json!({ "sessionId": dialog.session });
        if !text.is_empty() {
            request["text"] = json!(text);
        }
        if let Some(category) = dialog.category {
            request["category"] = json!(category);
        }
        cx.notify();
        cx.spawn_in(window, async move |owner, cx| {
            let result =
                transport::unary::<Value>("sessionFeedback/record", json!({ "request": request }))
                    .await;
            let _ = owner.update_in(cx, |hero, window, cx| match result {
                Ok(_) => {
                    hero.close_feedback(cx);
                    crate::diagnostics::set_card_count("feedbackRecorded", 1);
                    hero.show_success_toast(cx.t(NS, "toast.recorded"), window, cx);
                }
                Err(error) => {
                    log::warn!("sessionFeedback/record: {error}");
                    if let Some(dialog) = hero.feedback.as_mut() {
                        dialog.submitting = false;
                    }
                    hero.show_composer_toast(cx.t(NS, "error.generic"), window, cx);
                }
            });
        })
        .detach();
    }

    /// Oracle `Modal` with the `.dialog` override: 488px, panel radius.
    pub(super) fn feedback_dialog(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let dialog = self.feedback.as_ref()?;
        let theme = cx.theme();
        let p = theme.palette;
        let shadow = theme.elevation_prominent(p.alias_border_l4);
        let submitting = dialog.submitting;
        let focused = dialog.input.read(cx).focus_handle(cx).is_focused(window);
        let chips = CATEGORIES.iter().map(|&category| {
            let active = dialog.category == Some(category);
            div()
                .id(category)
                .flex()
                .items_center()
                .h(px(28.0))
                .px(px(12.0))
                .border(dsh_ui_prelude::components::hairline())
                .rounded(px(radius::SM))
                .text_size(px(13.0))
                .line_height(px(18.0))
                .map(|chip| {
                    if active {
                        chip.border_color(p.alias_button_primary_fill)
                            .bg(p.alias_button_primary_fill)
                            .text_color(p.alias_label_primary_foreground)
                    } else {
                        chip.border_color(p.alias_border_l4)
                            .text_color(p.alias_label_primary)
                            .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                    }
                })
                .map(|chip| {
                    if submitting {
                        chip.opacity(0.4)
                    } else {
                        chip.cursor_pointer()
                            .on_click(cx.listener(move |hero, _, _, cx| {
                                if let Some(dialog) = hero.feedback.as_mut() {
                                    dialog.category =
                                        (dialog.category != Some(category)).then_some(category);
                                }
                                cx.notify();
                            }))
                    }
                })
                .child(cx.t(NS, &format!("category.{category}")))
        });
        let card = div()
            .id("feedback-dialog")
            .flex()
            .flex_col()
            .gap(px(24.0))
            .w(px(488.0))
            .max_w_full()
            .pb(px(24.0))
            .overflow_hidden()
            .rounded(px(radius::PANEL))
            .bg(p.alias_bg_layer_2)
            .shadow(shadow)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_key_down(cx.listener(|hero, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    cx.stop_propagation();
                    hero.close_feedback(cx);
                }
            }))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .pt(px(22.0))
                            .px(px(24.0))
                            .pb(px(12.0))
                            .child(
                                div()
                                    .text_size(px(16.0))
                                    .line_height(px(24.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(p.alias_label_primary)
                                    .child(cx.t(NS, "dialog.title")),
                            )
                            .child(
                                div()
                                    .id("feedback-close")
                                    .flex()
                                    .flex_none()
                                    .items_center()
                                    .justify_center()
                                    .size(px(28.0))
                                    .rounded(px(radius::SM))
                                    .cursor_pointer()
                                    .text_color(p.alias_label_secondary)
                                    .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                                    .on_click(cx.listener(|hero, _, _, cx| hero.close_feedback(cx)))
                                    .child(icon("close-outline").size(14.0)),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .mt(px(8.0))
                            .px(px(24.0))
                            .child(div().flex().flex_wrap().gap(px(8.0)).children(chips))
                            .child(
                                div()
                                    .id("feedback-detail")
                                    .w_full()
                                    .min_h(px(116.0))
                                    .max_h(px(280.0))
                                    .mt(px(18.0))
                                    .px(px(14.0))
                                    .py(px(12.0))
                                    .border(dsh_ui_prelude::components::hairline())
                                    .border_color(if focused {
                                        p.alias_border_l3
                                    } else {
                                        p.alias_border_l4
                                    })
                                    .when(focused, |field| {
                                        field.shadow(vec![gpui::BoxShadow {
                                            color: p.alias_state_business_primary.into(),
                                            offset: gpui::point(px(0.0), px(0.0)),
                                            blur_radius: px(0.0),
                                            spread_radius: px(1.0),
                                        }])
                                    })
                                    .rounded(px(radius::LG))
                                    .bg(p.alias_bg_layer_1)
                                    .text_size(px(14.0))
                                    .line_height(px(22.0))
                                    .text_color(p.alias_label_primary)
                                    .overflow_y_scroll()
                                    .child(dialog.input.clone()),
                            ),
                    ),
            )
            .child(
                div().px(px(24.0)).child(
                    button(
                        "feedback-submit",
                        if submitting {
                            cx.t(ns::COMMON, "submitting")
                        } else {
                            cx.t(ns::COMMON, "submit")
                        },
                        ButtonVariant::Primary,
                        submitting,
                        cx,
                    )
                    .w_full()
                    .h(px(44.0))
                    .rounded(px(radius::LG))
                    .font_weight(FontWeight::MEDIUM)
                    .when(!submitting, |button| {
                        button.on_click(
                            cx.listener(|hero, _, window, cx| hero.submit_feedback(window, cx)),
                        )
                    }),
                ),
            );
        Some(
            gpui::deferred(
                div()
                    .id("feedback-backdrop")
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .p(px(24.0))
                    .occlude()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|hero, _, _, cx| hero.close_feedback(cx)),
                    )
                    .child(super::motion::modal_enter(
                        "feedback-mask-motion",
                        div().absolute().inset_0().bg(p.alias_bg_mask_1),
                    ))
                    .child(super::motion::modal_enter("feedback-dialog-motion", card)),
            )
            .with_priority(3)
            .into_any_element(),
        )
    }
}
