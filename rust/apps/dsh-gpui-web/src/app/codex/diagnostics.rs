//! client-diagnostics.jsx, diagnostic-health.js. Export only the report the user
//! just inspected.
use super::{super::session_menu, controls::Ui, t};
use dsh_ui_prelude::{ActiveTheme, Localize};
use gpui::{AnyElement, FontWeight, SharedString, div, prelude::*, px};
use serde_json::{Value, json};

const FILE: &str = "codex-subscription-diagnostics.json";

pub(super) fn pretty(report: &Value) -> Option<SharedString> {
    serde_json::to_string_pretty(report).ok().map(Into::into)
}
/// What can be said when the host does not answer.
pub(super) fn local() -> Value {
    json!({"format":"support-2","runtime":{"platform":std::env::consts::OS,"arch":std::env::consts::ARCH,"native":true},"serverDiagnostics":"unavailable"})
}

#[derive(Debug, PartialEq)]
struct Health {
    title: &'static str,
    value: &'static str,
    warn: bool,
    count: Option<u64>,
}
macro_rules! health {
    ($id:literal, $code:literal, $warn:expr, $count:expr) => {
        Health {
            title: concat!("diagnosticsHealth_", $id),
            value: concat!("diagnosticsHealth_", $id, "_", $code),
            warn: $warn,
            count: $count,
        }
    };
}
/// The report at a glance. The app and its host are one program here, so the
/// original's version and slot rows have nothing to compare.
fn health(report: &Value) -> Vec<Health> {
    let failed = report["network"]
        .as_array()
        .is_some_and(|events| events.iter().any(|event| event["status"] == "failed"))
        || report["lastModelStreamFailure"].is_object();
    let fallbacks = report["websocket"]["sseFallbacks"].as_u64().filter(|count| *count > 0);
    vec![
        if report["serverDiagnostics"] == "unavailable" {
            health!("server", "unavailable", true, None)
        } else {
            health!("server", "ok", false, None)
        },
        match report["account"].as_str() {
            Some("signed-in") => health!("account", "signed-in", false, None),
            Some("signed-out") => health!("account", "signed-out", false, None),
            _ => health!("account", "unknown", true, None),
        },
        match fallbacks {
            _ if failed => health!("transport", "failed", true, None),
            Some(_) => health!("transport", "sse-fallback", false, fallbacks),
            None => health!("transport", "ok", false, None),
        },
        match report["catalog"]["source"].as_str() {
            Some("online") => health!("catalog", "online", false, None),
            Some("cached") => health!("catalog", "cached", false, None),
            _ => health!("catalog", "unavailable", false, None),
        },
    ]
}
fn health_list(report: &str, ui: &Ui) -> impl IntoElement {
    let p = ui.cx.theme().palette;
    let report = serde_json::from_str(report).unwrap_or_default();
    div().flex().flex_wrap().gap(px(8.)).children(health(&report).into_iter().map(|row| {
        let mut value = ui.t(row.value).to_owned();
        if let Some(count) = row.count {
            value = value.replace("{count}", &count.to_string());
        }
        let warning = p.alias_state_warn_primary;
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(170.))
            .gap(px(2.))
            .px(px(10.))
            .py(px(8.))
            .border_1()
            .border_color(if row.warn { warning } else { p.alias_border_l2 })
            .rounded(px(8.))
            .text_size(px(12.))
            .line_height(px(17.))
            .child(div().text_color(p.alias_label_secondary).child(ui.t(row.title)))
            .child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(if row.warn { warning } else { p.alias_label_primary })
                    .child(value),
            )
    }))
}
pub(super) fn actions(report: &SharedString, ui: &Ui) -> AnyElement {
    let p = ui.cx.theme().palette;
    let mut group = div().flex().flex_wrap().gap(px(8.));
    for (id, copy) in [("diagnosticsCopy", true), ("diagnosticsDownload", false)] {
        let text = report.clone();
        group = group.child(ui.plain(
            id,
            t(ui.cx, id),
            true,
            move |_, window, cx| {
                let text = text.clone();
                let copied = copy.then(|| session_menu::copy_text(&text));
                    cx.spawn_in(window, async move |this, cx| {
                        let ok = if let Some(copied) = copied {
                            copied.await
                        } else {
                            crate::platform::blob_from_bytes(text.as_bytes(), "application/json")
                                .is_some_and(|blob| {
                                    crate::platform::save_blob(FILE, &blob)
                                        .is_ok()
                                })
                        };
                        let _ = this.update_in(cx, |h, w, cx| {
                            if ok {
                                let msg = if copy {
                                    t(cx, "diagnosticsCopied").into()
                                } else {
                                    cx.t("fileActions", "menu.downloadStarted")
                                };
                                h.show_success_toast(msg, w, cx);
                            } else {
                                let msg = if copy {
                                    t(cx, "diagnosticsCopyFailed").into()
                                } else {
                                    cx.t("fileActions", "menu.saveFailed")
                                };
                                h.show_warning_toast(msg, w, cx);
                            }
                        });
                    })
                    .detach();
            },
            ui.owner.clone(),
        ));
    }
    div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(group)
        .child(health_list(report, ui))
        .child(ui.fold("codex-report-fold", ui.t("diagnosticsPreview"), String::new(), false))
        .when(ui.s.open.contains("codex-report-fold"), |column| {
            column.child(
            div()
                .id("codex-report-text")
                .max_h(px(240.))
                .overflow_y_scroll()
                .px(px(12.))
                .py(px(10.))
                .rounded(px(8.))
                .bg(p.alias_bg_module_platform)
                .font_family(ui.cx.theme().typography.code_family.clone())
                .text_size(px(11.))
                .line_height(px(17.))
                .text_color(p.alias_label_secondary)
                .child(report.clone()),
            )
        })
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    // tests/diagnostic-health.test.mjs
    #[test]
    fn a_report_at_a_glance() {
        let codes = |report: Value| {
            let short = |row: &Health| (row.value.rsplit('_').next().unwrap(), row.warn);
            health(&report).iter().map(short).collect::<Vec<_>>()
        };
        assert_eq!(
            codes(json!({"account":"signed-in","catalog":{"source":"online"},"network":[{"status":"ok"}]})),
            [("ok", false), ("signed-in", false), ("ok", false), ("online", false)]
        );
        assert_eq!(codes(local()), [("unavailable", true), ("unknown", true), ("ok", false), ("unavailable", false)]);
        let fallback = json!({"account":"signed-out","catalog":{"source":"cached"},"websocket":{"sseFallbacks":2}});
        assert_eq!(codes(fallback.clone()), [("ok", false), ("signed-out", false), ("sse-fallback", false), ("cached", false)]);
        assert_eq!(health(&fallback)[2].count, Some(2));
        assert_eq!(codes(json!({"network":[{"status":"failed"}],"websocket":{"sseFallbacks":2}}))[2], ("failed", true));
        for row in health(&fallback).iter().chain(&health(&local())) {
            for key in [row.title, row.value] {
                assert_ne!(super::super::locale::text("en", key), key);
            }
        }
    }
}
