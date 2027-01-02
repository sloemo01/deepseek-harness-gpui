//! Composer prompt for Computer Use decisions (oracle `ApplicationApproval`,
//! registered in `conversation.composer` at priority -1).
//!
//! The provider asks through the existing `user-questions/request` channel
//! with one question whose id starts with `cua-` and whose intent is an
//! approval: application access, the real pointer, full control of the chat,
//! a parked window, the whole screen, Blender code and risky actions. That
//! question is drawn as the shared approval card instead of the generic
//! question form, and answered with the provider's own answer label, so no
//! second request or answer lifetime is created. Every other question keeps
//! the generic renderer.

use dsh_client_ui_core::interaction::{QuestionItem, RememberChoice, localized_text, question_approval_intent};
use dsh_client_ui_primitives::units::u146c::atoms::checkbox;
use dsh_client_ui_primitives::units::u131b::controls::{
    StateDotAppearance, StateDotState, state_dot,
};
use dsh_ui_prelude::hint::hover_card;
use dsh_ui_prelude::locale::Catalog;
use dsh_ui_prelude::metrics::radius;
use dsh_ui_prelude::{ActiveTheme, Localize};
use gpui::{
    AnyElement, App, Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, div,
    img, prelude::*, px,
};
use serde_json::{Value, json};

use super::super::cards::{ButtonVariant, button};
use super::{Hero, locales};

/// What the ids of the provider's questions start with.
const DECISION: &str = "cua-";
const APP_ACCESS: &str = "cua-app-access";

/// One Computer Use decision, with its copy resolved for the active locale.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::app) struct CuaApproval {
    pub item_id: String,
    pub title: String,
    pub description: Option<String>,
    pub subject_name: Option<String>,
    pub subject_icon: Option<String>,
    pub allow_label: String,
    pub approve: String,
    pub reject: String,
    pub always: Option<String>,
    pub remember: Option<RememberChoice>,
    pub default_allow: bool,
    /// Time-limited foreground choices: the answer label and its shown text.
    pub grants: Vec<(String, String)>,
    /// Application access carries the oracle's risk notice.
    pub risks: bool,
}

/// Provider display text in the active locale, English when it has none.
fn display(display: Option<&Value>, field: &str, locale: &str) -> Option<String> {
    display
        .and_then(|value| value.get(field))
        .and_then(|value| localized_text(value, locale))
}

/// `selectApplicationApproval`: exactly one question, a Computer Use id, and
/// an approval intent; anything else stays with the generic question card.
pub(in crate::app) fn select(questions: &[QuestionItem], locale: &str) -> Option<CuaApproval> {
    let [item] = questions else {
        return None;
    };
    if !item.id.starts_with(DECISION) {
        return None;
    }
    let intent = question_approval_intent(item)?;
    let shown = intent.display.as_ref();
    let mut grants: Vec<_> = item
        .intent
        .as_ref()
        .and_then(|intent| intent.get("grants"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|grant| {
            let label = grant.get("label")?.as_str()?.to_owned();
            let text = display(Some(grant), "display", locale).unwrap_or_else(|| label.clone());
            Some((label, text))
        })
        .take(2)
        .collect();
    if intent.remember.is_some() {
        grants.clear();
    }
    Some(CuaApproval {
        item_id: item.id.clone(),
        title: display(shown, "question", locale).unwrap_or_else(|| item.question.clone()),
        description: item
            .detail
            .as_ref()
            .map(|detail| display(shown, "detail", locale).unwrap_or_else(|| detail.clone())),
        subject_name: intent.subject_name.clone(),
        subject_icon: intent.subject_icon.clone(),
        allow_label: display(shown, "approve", locale).unwrap_or_else(|| intent.approve.clone()),
        approve: intent.approve,
        reject: intent.reject,
        always: if intent.remember.is_some() { None } else { intent.always },
        default_allow: shown.is_some() && display(shown, "approve", locale).is_none(),
        remember: intent.remember,
        grants,
        risks: item.id == APP_ACCESS,
    })
}

impl CuaApproval {
    fn labels(&self, remembered: bool) -> (&str, &str) {
        if remembered && let Some(pair) = &self.remember {
            return (&pair.approve, &pair.reject);
        }
        (&self.approve, &self.reject)
    }
}

/// The answer the provider reads: the selected label of its one question.
pub(in crate::app) fn answer(item_id: &str, label: &str) -> Value {
    json!({ "answers": [{ "id": item_id, "selected": [label] }] })
}

/// A provider icon as a GPUI image (PNG data URL only).
fn subject_image(url: &str) -> Option<std::sync::Arc<gpui::Image>> {
    super::decode_icon(url)
}

impl Hero {
    /// The shared approval card for one Computer Use decision.
    pub(in crate::app) fn cua_approval_card(
        &self,
        event_id: &str,
        approval: &CuaApproval,
        remembered: bool,
        countdown: Option<u64>,
        busy: bool,
        feedback: Option<SharedString>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let locale = cx.global::<Catalog>().locale();
        let respond = |id: &'static str,
                       label: SharedString,
                       variant: ButtonVariant,
                       answer_label: String,
                       cx: &mut Context<Self>| {
            let event_id = event_id.to_owned();
            let item_id = approval.item_id.clone();
            let mut control = button(id, label, variant, busy, cx);
            if !busy {
                control = control.on_click(cx.listener(move |hero, _, _, cx| {
                    if hero.question_choice_current(&event_id, remembered) {
                        hero.answer_cua_approval(event_id.clone(), &item_id, &answer_label, cx);
                    }
                }));
            }
            control
        };
        let remember = approval.remember.as_ref().map(|_| {
            let owner = cx.weak_entity();
            let id = event_id.to_owned();
            let label = if approval.subject_name.is_some() { "rememberChoiceForApp" } else { "rememberChoice" };
            checkbox(
                "cua-remember", remembered,
                div().min_w_0().text_size(px(13.0)).line_height(px(20.0))
                    .text_color(p.alias_label_secondary).child(cx.t("approval", label)),
                busy, false, std::rc::Rc::new(move |checked, _, cx| {
                    let _ = owner.update(cx, |hero, cx| hero.remember_question(&id, checked, cx));
                }), cx,
            ).flex_grow().flex_basis(px(200.0)).min_w_0()
        });
        let (approve_label, reject_label) = approval.labels(remembered);
        let reject = respond(
            "cua-approval-reject",
            match countdown {
                Some(seconds) => cx.t_with("approval", "rejectCountdown", &[("seconds", &seconds.to_string())]),
                None => cx.t("approval", "reject"),
            },
            ButtonVariant::Outline,
            reject_label.to_owned(),
            cx,
        );
        let allow = respond(
            "cua-approval-allow",
            if approval.default_allow {
                cx.t("approval", if approval.remember.is_some() { "allow" } else { "allowOnce" })
            } else {
                SharedString::from(approval.allow_label.clone())
            },
            if approval.always.is_some() {
                ButtonVariant::Outline
            } else {
                ButtonVariant::Primary
            },
            approve_label.to_owned(),
            cx,
        );
        let always = approval.always.clone().map(|label| {
            respond(
                "cua-approval-always",
                cx.t("approval", "allowAlways"),
                ButtonVariant::Primary,
                label,
                cx,
            )
        });
        let grants: Vec<_> = approval
            .grants
            .iter()
            .zip(["cua-approval-grant-window", "cua-approval-grant-app"])
            .map(|((label, text), id)| {
                respond(
                    id,
                    SharedString::from(text.clone()),
                    ButtonVariant::Outline,
                    label.clone(),
                    cx,
                )
            })
            .collect();
        let warning = approval.risks.then(|| {
            let title = locales::get(locale, locales::keys::APPROVAL_RISK_TITLE);
            let detail = locales::get(locale, locales::keys::APPROVAL_RISK_NOTICE);
            div()
                .id("cua-approval-risks")
                .relative()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(4.0))
                .px(px(6.0))
                .rounded(px(radius::XS))
                .bg(p.alias_state_warn_tertiary)
                .text_color(p.alias_state_warn_primary)
                .text_size(px(12.0))
                .line_height(px(18.0))
                .child(dsh_ui_prelude::icon("warning-outline").size(12.0))
                .child(locales::get(locale, locales::keys::APPROVAL_RISKS))
                .child(hover_card("cua-approval-risks-card", move |cx: &mut App| {
                    let p = cx.theme().palette;
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .max_w(px(320.0))
                        .text_size(px(13.0))
                        .line_height(px(20.0))
                        .child(
                            div()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.alias_label_primary)
                                .child(title),
                        )
                        .children(detail.split("\n\n").map(|paragraph| {
                            div()
                                .text_color(p.alias_label_secondary)
                                .child(paragraph)
                        }))
                        .into_any_element()
                }))
        });
        let subject = approval.subject_name.clone().map(|name| {
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .children(
                    approval
                        .subject_icon
                        .as_deref()
                        .and_then(subject_image)
                        .map(|icon| img(icon).size(px(40.0)).flex_none()),
                )
                .child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .text_size(px(14.0))
                        .child(name),
                )
        });
        div()
            .id("cua-approval-card")
            .flex()
            .flex_col()
            .w_full()
            .overflow_hidden()
            .border_1()
            .border_color(p.alias_state_warn_secondary)
            .rounded(px(radius::XL))
            .bg(p.specific_input_major)
            .text_color(p.alias_label_primary)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .px(px(16.0))
                    .py(px(10.0))
                    .rounded_t(px(radius::XL - 1.0))
                    .bg(p.alias_state_warn_tertiary)
                    .text_size(px(13.0))
                    .line_height(px(18.0))
                    .text_color(p.alias_state_warn_primary)
                    .child(state_dot(
                        if busy {
                            StateDotState::Ongoing
                        } else {
                            StateDotState::Warning
                        },
                        None,
                        StateDotAppearance::Dot,
                        true,
                        "cua-approval-dot",
                        cx,
                    ))
                    .child(cx.t("approval", "waiting")),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .px(px(16.0))
                    .pt(px(12.0))
                    .children(subject)
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                // Shrinks so a long title wraps in a narrow window.
                                div()
                                    .min_w_0()
                                    .text_size(px(15.0))
                                    .line_height(px(24.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(approval.title.clone()),
                            )
                            .children(warning),
                    )
                    .children(approval.description.clone().map(|description| {
                        div()
                            .text_size(px(13.0))
                            .line_height(px(20.0))
                            .text_color(p.alias_label_secondary)
                            .child(description)
                    }))
                    .children(feedback.map(|text| {
                        div()
                            .text_size(px(12.0))
                            .line_height(px(18.0))
                            .text_color(p.alias_state_error_primary)
                            .child(text)
                    })),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap_x(px(16.0))
                    .gap_y(px(10.0))
                    .px(px(16.0))
                    .py(px(14.0))
                    .flex_wrap()
                    .children(remember)
                    .child(div().flex().flex_wrap().justify_end().gap(px(8.0))
                        .child(reject)
                        .children(grants)
                        .child(allow)
                        .children(always)),
            )
            .into_any_element()
    }

    fn answer_cua_approval(
        &mut self,
        event_id: String,
        item_id: &str,
        label: &str,
        cx: &mut Context<Self>,
    ) {
        if self.approvals.was_read(&event_id) {
            self.settle_question(event_id, Ok(answer(item_id, label)), cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, intent: Value) -> QuestionItem {
        QuestionItem {
            id: id.into(),
            question: "Allow access to Notes?".into(),
            detail: Some("Notes will be controlled.".into()),
            header: None,
            options: Vec::new(),
            multi_select: false,
            intent: Some(intent),
        }
    }

    fn approval_intent() -> Value {
        json!({
            "kind": "approval",
            "approve": "Allow",
            "reject": "Deny",
            "always": "Always allow",
            "subject": {"name": "Notes"},
            "display": {
                "question": {"en": "Allow Notes?", "zh": "允许 Notes？"},
                "approve": {"en": "Allow once"},
            },
        })
    }

    #[test]
    fn only_a_single_computer_use_approval_is_selected() {
        let selected = select(&[item("cua-app-access", approval_intent())], "zh").expect("selected");
        assert_eq!(selected.title, "允许 Notes？");
        assert_eq!(selected.allow_label, "Allow once");
        // A field without display copy keeps the provider's text.
        assert_eq!(selected.description.as_deref(), Some("Notes will be controlled."));
        assert_eq!(selected.approve, "Allow");
        assert_eq!(selected.reject, "Deny");
        assert_eq!(selected.always.as_deref(), Some("Always allow"));
        assert_eq!(selected.subject_name.as_deref(), Some("Notes"));
        assert!(selected.risks);

        let input = select(&[item("cua-system-input", approval_intent())], "en").expect("selected");
        assert_eq!(input.title, "Allow Notes?");
        assert!(!input.risks);
        for id in ["cua-full-control", "cua-park-window", "cua-screen", "cua-blender-code", "cua-risk"] {
            let card = select(&[item(id, approval_intent())], "en").unwrap_or_else(|| panic!("{id} has no card"));
            assert!(!card.risks && card.item_id == id);
        }

        // Another id, a non-approval intent, or several questions stay generic.
        assert!(select(&[item("other", approval_intent())], "en").is_none());
        assert!(select(&[item("cua-app-access", json!({"kind": "plan-review"}))], "en").is_none());
        let pair = [
            item("cua-app-access", approval_intent()),
            item("cua-system-input", approval_intent()),
        ];
        assert!(select(&pair, "en").is_none());
    }

    #[test]
    fn timed_foreground_choices_are_shown_in_the_active_locale() {
        let mut intent = approval_intent();
        intent["grants"] = json!([
            {"label": "Allow this window for 10 minutes", "display": {"en": "Allow this window for 10 minutes", "zh": "允许此窗口 10 分钟"}},
            {"label": "Allow this app for 10 minutes"},
        ]);
        let input = select(&[item("cua-system-input", intent)], "zh").expect("selected");
        assert_eq!(
            input.grants,
            [
                (
                    "Allow this window for 10 minutes".to_owned(),
                    "允许此窗口 10 分钟".to_owned()
                ),
                (
                    "Allow this app for 10 minutes".to_owned(),
                    "Allow this app for 10 minutes".to_owned()
                ),
            ]
        );
        let plain = select(&[item("cua-system-input", approval_intent())], "zh").expect("selected");
        assert!(plain.grants.is_empty());
    }

    #[test]
    fn remember_is_opt_in_for_both_explicitly_offered_choices() {
        let mut question = item("cua-app-access", json!({
            "kind":"approval", "approve":"Once", "reject":"No",
            "remember":{"approve":"Always", "reject":"Never"}
        }));
        let selected = |q: &QuestionItem| select(std::slice::from_ref(q), "en").unwrap();
        assert!(selected(&question).remember.is_none());
        question.options = ["Once", "No", "Always", "Never"].map(|label| {
            dsh_client_ui_core::interaction::QuestionOption { label: label.to_owned(), description: None }
        }).to_vec();
        let approval = selected(&question);
        assert_eq!(approval.labels(false), ("Once", "No"));
        assert_eq!(approval.labels(true), ("Always", "Never"));
        question.intent.as_mut().unwrap()["remember"]["reject"] = json!("Once");
        assert!(selected(&question).remember.is_none());
    }

    #[test]
    fn the_answer_selects_the_provider_label() {
        assert_eq!(
            answer("cua-app-access", "Always allow"),
            json!({"answers": [{"id": "cua-app-access", "selected": ["Always allow"]}]})
        );
    }
}
