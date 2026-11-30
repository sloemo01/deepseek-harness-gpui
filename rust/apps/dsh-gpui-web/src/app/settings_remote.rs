//! Settings > Remote connection: availability warning, the tokenised access
//! link with Copy link, and the pending pairing requests
//! (`remoteConnection/status`, `loginUrl`, `pairingRequests`).

use dsh_ui_prelude::{ActiveTheme, Localize};
use gpui::{
    ClipboardItem, Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window,
    div, prelude::*, px,
};
use serde_json::{Value, json};

use super::Hero;
use crate::transport;

/// One pending pairing request row.
struct Pairing {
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
    failed: bool,
}

impl Hero {
    pub(super) fn load_remote(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.settings.remote.failed = false;
        self.settings.remote.pairing_failed = false;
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
            let pairing =
                transport::unary::<Value>("remoteConnection/pairingRequests", json!({})).await;
            let _ = owner.update_in(cx, |hero, _, cx| {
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
                .gap(px(8.0))
                .mt(px(16.0))
                .p(px(16.0))
                .rounded(px(12.0))
                .border(dsh_ui_prelude::components::hairline())
                .border_color(p.alias_border_l3)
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
        let caution = (!remote.availability.is_empty() && remote.availability != "available")
            .then(|| {
                div()
                    .flex()
                    .gap(px(10.0))
                    .mt(px(12.0))
                    .p(px(12.0))
                    .rounded(px(12.0))
                    .bg(p.alias_state_warn_tertiary)
                    .text_size(px(13.0))
                    .line_height(px(20.0))
                    .child(
                        dsh_ui_prelude::icons::icon("warning-outline")
                            .size(18.0)
                            .color(p.alias_state_warn_label),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(cx.t("remoteConnection", &remote.availability)),
                    )
            });
        let copy_label = if remote.copied {
            cx.t("remoteConnection", "linkCopied")
        } else {
            cx.t("remoteConnection", "copyLink")
        };
        let pairing_body = if remote.pairing_failed {
            div()
                .text_color(p.alias_state_error_primary)
                .child(cx.t("remoteConnection", "pairing.readFailed"))
                .into_any_element()
        } else {
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .children(remote.pairing.iter().flatten().map(|request| {
                    let code = if request.code.len() > 4 {
                        format!("{} {}", &request.code[..4], &request.code[4..])
                    } else {
                        request.code.clone()
                    };
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .text_size(px(13.0))
                        .child(
                            div()
                                .text_color(p.alias_label_tertiary)
                                .child(cx.t("remoteConnection", "pairing.code")),
                        )
                        .child(div().font_weight(FontWeight::MEDIUM).child(code))
                        .child(
                            div()
                                .text_color(p.alias_label_tertiary)
                                .child(cx.t("remoteConnection", "pairing.sourceIp")),
                        )
                        .child(if request.source_ip.is_empty() {
                            cx.t("remoteConnection", "pairing.sourceIpUnknown").to_string()
                        } else {
                            request.source_ip.clone()
                        })
                }))
                .into_any_element()
        };
        div()
            .pt(px(8.0))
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
                            .gap(px(8.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .text_size(px(13.0))
                                    .text_color(p.alias_label_tertiary)
                                    .child(link_text.clone()),
                            )
                            .child(
                                div()
                                    .id("remote-copy-link")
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
                            .text_size(px(12.0))
                            .line_height(px(18.0))
                            .text_color(p.alias_label_tertiary)
                            .child(cx.t("remoteConnection", "pairing.description")),
                    )
                    .child(pairing_body),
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
