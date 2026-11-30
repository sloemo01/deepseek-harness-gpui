//! Settings > Remote connection: the access address and a one-time login QR
//! code (`remoteConnection/status`, `remoteConnection/loginUrl`).

use dsh_ui_prelude::{ActiveTheme, Localize};
use gpui::{
    AnyElement, Context, FontWeight, IntoElement, ParentElement, Styled, Window, div, prelude::*,
    px,
};
use serde_json::{Value, json};

use super::Hero;
use crate::transport;

/// Loaded Remote connection state.
#[derive(Default)]
pub(super) struct Remote {
    url: Option<String>,
    login_url_allowed: bool,
    qr: Option<String>,
    failed: bool,
    busy: bool,
}

impl Hero {
    pub(super) fn load_remote(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.settings.remote.failed = false;
        cx.spawn_in(window, async move |owner, cx| {
            let result =
                transport::unary::<Value>("remoteConnection/status", json!({"id": null})).await;
            let _ = owner.update_in(cx, |hero, _, cx| {
                let remote = &mut hero.settings.remote;
                match result {
                    Ok(status) => {
                        remote.url = status.get("url").and_then(Value::as_str).map(str::to_owned);
                        remote.login_url_allowed = status
                            .get("loginUrlAllowed")
                            .and_then(Value::as_bool)
                            .unwrap_or(false)
                            && status.get("availability").and_then(Value::as_str)
                                == Some("available");
                    }
                    Err(error) => {
                        log::warn!("{error}");
                        remote.failed = true;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn generate_login_qr(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.settings.remote.busy = true;
        self.settings.remote.failed = false;
        cx.spawn_in(window, async move |owner, cx| {
            let result = transport::unary::<Value>("remoteConnection/loginUrl", json!({})).await;
            let _ = owner.update_in(cx, |hero, _, cx| {
                let remote = &mut hero.settings.remote;
                remote.busy = false;
                match result.ok().as_ref().and_then(Value::as_str) {
                    Some(url) => remote.qr = Some(url.to_owned()),
                    None => remote.failed = true,
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn remote_section(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        let remote = &self.settings.remote;
        let row = |title: gpui::SharedString, body: AnyElement| {
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .py(px(16.0))
                .border_b(dsh_ui_prelude::components::hairline())
                .border_color(p.alias_border_l2)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .pr(px(48.0))
                        .text_size(px(14.0))
                        .line_height(px(22.0))
                        .child(title),
                )
                .child(body)
        };
        let qr = remote.qr.clone().map(|url| {
            let modules = super::qr::encode_qr_modules(&url).unwrap_or_default();
            let (dark, light) = (gpui::black(), gpui::white());
            gpui::canvas(
                |_, _, _| (),
                move |bounds, (), window, _| {
                    let size = bounds.size.width.min(bounds.size.height);
                    window.paint_quad(gpui::fill(
                        gpui::Bounds::new(bounds.origin, gpui::size(size, size)),
                        light,
                    ));
                    let count = modules.len() as f32;
                    let cell = f32::from(size) / (count + 8.0);
                    for (y, line) in modules.iter().enumerate() {
                        for (x, on) in line.iter().enumerate() {
                            if *on {
                                window.paint_quad(gpui::fill(
                                    gpui::Bounds::new(
                                        gpui::point(
                                            bounds.origin.x + px(cell * (x as f32 + 4.0)),
                                            bounds.origin.y + px(cell * (y as f32 + 4.0)),
                                        ),
                                        gpui::size(px(cell), px(cell)),
                                    ),
                                    dark,
                                ));
                            }
                        }
                    }
                },
            )
            .size(px(240.0))
            .flex_none()
        });
        let generate_label = if remote.qr.is_some() {
            cx.t("remoteConnection", "regenerate")
        } else {
            cx.t("remoteConnection", "generate")
        };
        let enabled = remote.login_url_allowed && !remote.busy;
        div()
            .pt(px(8.0))
            .child(
                div()
                    .text_size(px(16.0))
                    .line_height(px(24.0))
                    .font_weight(FontWeight::MEDIUM)
                    .child(cx.t("remoteConnection", "title")),
            )
            .child(row(
                cx.t("remoteConnection", "addressTitle"),
                div()
                    .text_size(px(14.0))
                    .text_color(p.alias_label_tertiary)
                    .child(remote.url.clone().unwrap_or_default())
                    .into_any_element(),
            ))
            .child(row(
                cx.t("remoteConnection", "qrTitle"),
                div()
                    .id("remote-generate")
                    .flex()
                    .items_center()
                    .h(px(36.0))
                    .px(px(14.0))
                    .rounded(px(10.0))
                    .bg(p.alias_bg_module_platform)
                    .text_size(px(14.0))
                    .when(enabled, |button| {
                        button.cursor_pointer().on_click(
                            cx.listener(|hero, _, window, cx| hero.generate_login_qr(window, cx)),
                        )
                    })
                    .when(!enabled, |button| button.opacity(0.5))
                    .child(generate_label)
                    .into_any_element(),
            ))
            .children(qr.map(|qr| div().py(px(16.0)).child(qr)))
            .when(remote.failed, |column| {
                column.child(
                    div()
                        .py(px(8.0))
                        .text_color(p.alias_state_error_primary)
                        .child(cx.t("remoteConnection", "retry")),
                )
            })
    }
}
