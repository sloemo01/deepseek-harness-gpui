//! Settings > Remote connection: availability warning, the tokenised access
//! link with Copy link, and the pending pairing requests
//! (`remoteConnection/status`, `loginUrl`, `pairingRequests`).

use std::time::Duration;

use dsh_ui_prelude::{ActiveTheme, Localize};
use gpui::{
    ClipboardItem, Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, Task,
    Window, div, prelude::*, px,
};
use serde_json::{Value, json};

use super::{
    Hero,
    cards::{ButtonVariant, button_frame},
};
use crate::transport;
use dsh_ui_prelude::metrics::radius;

/// One pending pairing request row.
struct Pairing {
    id: String,
    code: String,
    source_ip: String,
}

/// Loaded Remote connection state.
#[derive(Default)]
pub(super) struct Remote {
    url: Option<String>,
    /// Status `availability`: `available`, `unreachable-host` or `untrusted-host`.
    availability: String,
    link: Option<String>,
    copied: bool,
    pairing: Option<Vec<Pairing>>,
    pairing_failed: bool,
    pairing_poll: Option<Task<()>>,
    /// A `decidePairing` call is in flight; both buttons disable.
    deciding: bool,
    failed: bool,
}

impl Remote {
    pub(super) fn stop_pairing_poll(&mut self) {
        self.pairing_poll = None;
        self.pairing = None;
        self.pairing_failed = false;
    }
}

impl Hero {
    pub(super) fn load_remote(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.start_pairing_poll(window, cx);
        self.settings.remote.failed = false;
        cx.spawn_in(window, async move |owner, cx| {
            let status =
                transport::unary::<Value>("remoteConnection/status", json!({"id": null})).await;
            let mut allowed = false;
            let _ = owner.update_in(cx, |hero, _, cx| {
                let remote = &mut hero.settings.remote;
                match &status {
                    Ok(status) => {
                        remote.url = status.get("url").and_then(Value::as_str).map(str::to_owned);
                        remote.availability = status
                            .get("availability")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_owned();
                        allowed = status
                            .get("loginUrlAllowed")
                            .and_then(Value::as_bool)
                            .unwrap_or(false);
                    }
                    Err(error) => {
                        log::warn!("{error}");
                        remote.failed = true;
                    }
                }
                cx.notify();
            });
            if allowed
                && let Ok(Value::String(url)) =
                    transport::unary::<Value>("remoteConnection/loginUrl", json!({})).await
            {
                let _ = owner.update_in(cx, |hero, _, cx| {
                    hero.settings.remote.link = Some(url);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn start_pairing_poll(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.settings.remote.pairing_failed = false;
        self.settings.remote.pairing_poll = Some(cx.spawn_in(window, async move |owner, cx| {
            loop {
                let pairing =
                    transport::unary::<Value>("remoteConnection/pairingRequests", json!({})).await;
                let delay = pairing
                    .as_ref()
                    .ok()
                    .and_then(|value| value.get("pollIntervalMs"))
                    .and_then(Value::as_u64)
                    .filter(|ms| *ms > 0);
                if owner
                    .update_in(cx, |hero, _, cx| {
                        let remote = &mut hero.settings.remote;
                        match pairing {
                            Ok(value) => {
                                remote.pairing = Some(
                                    value
                                        .get("requests")
                                        .and_then(Value::as_array)
                                        .map(|rows| {
                                            rows.iter()
                                                .map(|row| Pairing {
                                                    id: row
                                                        .get("id")
                                                        .and_then(Value::as_str)
                                                        .unwrap_or_default()
                                                        .to_owned(),
                                                    code: row
                                                        .get("code")
                                                        .and_then(Value::as_str)
                                                        .unwrap_or_default()
                                                        .to_owned(),
                                                    source_ip: row
                                                        .get("sourceIp")
                                                        .and_then(Value::as_str)
                                                        .unwrap_or_default()
                                                        .to_owned(),
                                                })
                                                .collect()
                                        })
                                        .unwrap_or_default(),
                                );
                            }
                            Err(error) => {
                                log::warn!("{error}");
                                remote.pairing_failed = true;
                            }
                        }
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
                let Some(delay) = delay else { break };
                cx.background_executor()
                    .timer(Duration::from_millis(delay))
                    .await;
            }
        }));
    }

    /// `remoteConnection/decidePairing`: commit the owner's decision, announce
    /// the outcome, and re-read the pending list.
    fn decide_pairing(
        &mut self,
        id: String,
        decision: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.settings.remote.deciding {
            return;
        }
        self.settings.remote.deciding = true;
        cx.notify();
        cx.spawn_in(window, async move |owner, cx| {
            let result = transport::unary::<Value>(
                "remoteConnection/decidePairing",
                json!({"id": id, "decision": decision}),
            )
            .await;
            let notice = match &result {
                Ok(Value::String(outcome))
                    if matches!(outcome.as_str(), "approved" | "denied" | "unavailable") =>
                {
                    outcome.clone()
                }
                _ => "failed".to_owned(),
            };
            let _ = owner.update_in(cx, |hero, window, cx| {
                hero.settings.remote.deciding = false;
                let text = cx.t("remoteConnection", &format!("pairing.{notice}"));
                if notice != "failed" {
                    if let Some(rows) = &mut hero.settings.remote.pairing {
                        rows.retain(|row| row.id != id);
                    }
                    if hero.settings.remote.pairing_poll.is_some() {
                        hero.start_pairing_poll(window, cx);
                    }
                }
                if matches!(notice.as_str(), "approved" | "denied") {
                    hero.show_success_toast(text, window, cx);
                } else {
                    hero.show_toast(text, window, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn remote_section(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        let remote = &self.settings.remote;
        let card = || {
            div()
                .flex()
                .flex_col()
                .gap(px(16.0))
                .mt(px(12.0))
                .p(px(16.0))
                .rounded(px(radius::XL))
                .border(dsh_ui_prelude::components::hairline())
                .border_color(p.alias_border_l4)
                .bg(p.alias_bg_layer_2)
        };
        let heading = |text: SharedString| {
            div()
                .text_size(px(14.0))
                .line_height(px(22.0))
                .font_weight(FontWeight::MEDIUM)
                .child(text)
        };
        let link_text = remote
            .link
            .clone()
            .or_else(|| remote.url.clone())
            .unwrap_or_default();
        let warning_box = |message: SharedString| {
            let warning: gpui::Hsla = p.alias_state_warn_primary.into();
            div()
                .flex()
                .gap(px(8.0))
                .p(px(12.0))
                .rounded(px(radius::LG))
                .border(dsh_ui_prelude::components::hairline())
                .border_color(warning.opacity(0.4))
                .bg(p.alias_state_warn_tertiary)
                .text_size(px(13.0))
                .line_height(px(20.0))
                .child(
                    div().mt(px(2.0)).flex_none().child(
                        dsh_ui_prelude::icons::icon("warning-outline")
                            .size(16.0)
                            .color(warning),
                    ),
                )
                .child(div().flex_1().min_w_0().child(message))
        };
        let caution = (!remote.availability.is_empty() && remote.availability != "available")
            .then(|| warning_box(cx.t("remoteConnection", &remote.availability)).mt(px(12.0)));
        let copy_label = if remote.copied {
            cx.t("remoteConnection", "linkCopied")
        } else {
            cx.t("remoteConnection", "copyLink")
        };
        let has_requests = remote.pairing.iter().flatten().next().is_some();
        // The address fades out under this instead of ending in an ellipsis.
        let fade = gpui::linear_gradient(
            90.0,
            gpui::linear_color_stop(gpui::Hsla::from(p.alias_bg_layer_2).opacity(0.0), 0.55),
            gpui::linear_color_stop(p.alias_bg_layer_2, 0.98),
        );
        let pairing_body =
            if remote.pairing_failed {
                div()
                    .text_color(p.alias_state_error_primary)
                    .child(cx.t("remoteConnection", "pairing.readFailed"))
                    .into_any_element()
            } else {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(16.0))
                    .children(
                        remote
                            .pairing
                            .iter()
                            .flatten()
                            .any(|_| true)
                            .then(|| warning_box(cx.t("remoteConnection", "pairing.permission"))),
                    )
                    .children(remote.pairing.iter().flatten().enumerate().map(
                        |(index, request)| {
                            let mut code: Vec<_> = request
                                .code
                                .chars()
                                .map(|digit| digit.to_string())
                                .collect();
                            if code.len() > 4 {
                                code.insert(4, "\u{00a0}".into());
                            }
                            let deciding = remote.deciding;
                            let action =
                                |slot: &'static str,
                                 variant: ButtonVariant,
                                 label: SharedString,
                                 decision: &'static str,
                                 cx: &mut Context<Self>| {
                                    let id = request.id.clone();
                                    button_frame(
                                        SharedString::from(format!("pairing-{slot}-{index}")),
                                        variant,
                                        deciding,
                                        cx,
                                    )
                                    .h(px(28.0))
                                    .px(px(10.0))
                                    .rounded(px(radius::SM))
                                    .text_size(px(12.0))
                                    .line_height(px(18.0))
                                    .when(index == 0 && decision == "deny", |button| {
                                        button.relative().child(
                                            gpui::canvas(
                                                |_, _, _| (),
                                                |bounds, (), _, _| {
                                                    crate::diagnostics::pairing_deny_bounds(bounds)
                                                },
                                            )
                                            .absolute()
                                            .inset_0(),
                                        )
                                    })
                                    .when(!deciding, |button| {
                                        button.on_click(cx.listener(move |hero, _, window, cx| {
                                            hero.decide_pairing(id.clone(), decision, window, cx);
                                        }))
                                    })
                                    .child(label)
                                };
                            div()
                                .flex()
                                .items_center()
                                .gap(px(12.0))
                                .min_w_0()
                                .p(px(12.0))
                                .rounded(px(radius::MD))
                                .border(dsh_ui_prelude::components::hairline())
                                .border_color(p.alias_border_l2)
                                .text_size(px(13.0))
                                .line_height(px(20.0))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .flex()
                                        .flex_col()
                                        .gap(px(8.0))
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(px(8.0))
                                                .child(
                                                    div()
                                                        .text_color(p.alias_label_secondary)
                                                        .child(
                                                            cx.t(
                                                                "remoteConnection",
                                                                "pairing.code",
                                                            ),
                                                        ),
                                                )
                                                .child(
                                                    div()
                                                        .flex()
                                                        .gap(px(2.0))
                                                        .pr(px(2.0))
                                                        .font_family(
                                                            cx.theme()
                                                                .typography
                                                                .code_family
                                                                .clone(),
                                                        )
                                                        .text_size(px(16.0))
                                                        .line_height(px(24.0))
                                                        .children(code),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .gap(px(8.0))
                                                .text_color(p.alias_label_secondary)
                                                .child(cx.t("remoteConnection", "pairing.sourceIp"))
                                                .child(if request.source_ip.is_empty() {
                                                    cx.t(
                                                        "remoteConnection",
                                                        "pairing.sourceIpUnknown",
                                                    )
                                                    .to_string()
                                                } else {
                                                    request.source_ip.clone()
                                                }),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_none()
                                        .gap(px(8.0))
                                        .child(action(
                                            "approve",
                                            ButtonVariant::Primary,
                                            cx.t("remoteConnection", "pairing.approve"),
                                            "allow",
                                            cx,
                                        ))
                                        .child(action(
                                            "deny",
                                            ButtonVariant::Outline,
                                            cx.t("remoteConnection", "pairing.deny"),
                                            "deny",
                                            cx,
                                        )),
                                )
                        },
                    ))
                    .into_any_element()
            };
        div()
            .pt(px(2.0))
            .child(
                div()
                    .text_size(px(16.0))
                    .line_height(px(24.0))
                    .font_weight(FontWeight::MEDIUM)
                    .child(cx.t("remoteConnection", "title")),
            )
            .children(caution)
            .child(
                card()
                    .child(heading(cx.t("remoteConnection", "addressTitle")))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(12.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .flex_1()
                                    .min_w_0()
                                    .h(px(28.0))
                                    .px(px(10.0))
                                    .rounded(px(8.0))
                                    .border(dsh_ui_prelude::components::hairline())
                                    .border_color(p.alias_border_l2)
                                    .font_family(cx.theme().typography.code_family.clone())
                                    .text_size(px(13.0))
                                    .line_height(px(20.0))
                                    .child(
                                        div()
                                            .relative()
                                            .flex_1()
                                            .min_w_0()
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .child(link_text.clone())
                                            .child(div().absolute().inset_0().bg(fade)),
                                    ),
                            )
                            .child(
                                div()
                                    .id("remote-copy-link")
                                    .hit_slop(px(0.0), dsh_ui_prelude::touch::slop(28.0))
                                    .flex()
                                    .items_center()
                                    .h(px(28.0))
                                    .px(px(10.0))
                                    .rounded(px(8.0))
                                    .border(dsh_ui_prelude::components::hairline())
                                    .border_color(p.alias_border_l3)
                                    .text_size(px(12.0))
                                    .cursor_pointer()
                                    .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                                    .on_click(cx.listener(move |hero, _, _, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(
                                            link_text.clone(),
                                        ));
                                        hero.settings.remote.copied = true;
                                        cx.notify();
                                    }))
                                    .child(copy_label),
                            ),
                    )
                    .when(remote.copied && remote.link.is_some(), |card| {
                        card.child(
                            div()
                                .text_size(px(12.0))
                                .line_height(px(18.0))
                                .text_color(p.alias_label_tertiary)
                                .child(cx.t("remoteConnection", "linkWarning")),
                        )
                    }),
            )
            .child(
                card()
                    .child(heading(cx.t("remoteConnection", "pairing.title")))
                    .child(
                        div()
                            .text_size(px(13.0))
                            .line_height(px(20.0))
                            .text_color(p.alias_label_secondary)
                            .child(cx.t("remoteConnection", "pairing.description")),
                    )
                    .children((remote.pairing_failed || has_requests).then_some(pairing_body)),
            )
            .when(remote.failed, |column| {
                column.child(
                    div()
                        .py(px(8.0))
                        .text_color(p.alias_state_error_primary)
                        .child(cx.t("remoteConnection", "loadFailed")),
                )
            })
    }
}
