//! DSH in the ChatGPT app on a phone: the switch, a code to pair with and the
//! paired phones (client-remote-control.jsx).
use super::{
    super::{Hero, qr::encode_qr_modules},
    controls::Ui,
    figures, language,
    page::problem,
    quota,
    settings::rpc,
};
use dsh_ui_prelude::{ActiveTheme, morph::morph};
use gpui::{
    AnyElement, Bounds, Context, Div, FontWeight, IntoElement, Window, canvas, div, fill, point, prelude::*, px, size,
};
use serde_json::{Value, json};
use std::time::Duration;

const STATUS: &str = "codexSubscription/remote.status";
const CLIENTS: &str = "codexSubscription/remote.clients";
const PAIR: &str = "codexSubscription/remote.pair";
const PAIRED: &str = "codexSubscription/remote.pair-status";
const REVOKE: &str = "codexSubscription/remote.revoke";
const LINK: &str = "https://chatgpt.com/codex/pair?pairing_code=";
/// One round of reading: the connection is read in each, the code in use every
/// other one, and the phones every tenth.
const ROUND: Duration = Duration::from_secs(2);
/// The white edge a scanner needs, in modules.
const QUIET: usize = 2;
const QR: f32 = 168.;

/// What the host last said about the phones.
#[derive(Default)]
pub(crate) struct Remote {
    status: Value,
    clients: Value,
    /// The code on show, with `expiresAt` in milliseconds.
    pairing: Value,
    modules: Vec<Vec<bool>>,
    busy: bool,
    failed: bool,
    /// The phone being removed.
    removing: String,
    /// The running reader; another one replaces it.
    run: u64,
}

impl Remote {
    fn expired(&self, now: i64) -> bool {
        self.pairing["expiresAt"].as_i64().is_none_or(|at| at <= now)
    }
}

impl Hero {
    /// Follow the connection for as long as the page shows it.
    pub(super) fn load_phones(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.subscription.tab() != "more" {
            return;
        }
        let remote = &mut self.subscription.remote;
        remote.run += 1;
        let run = remote.run;
        cx.spawn_in(window, async move |this, cx| {
            for round in 0usize.. {
                let wanted = this.update(cx, |hero, _| {
                    let open = hero.subscription_visible() && hero.subscription.tab() == "more";
                    let on = hero.subscription.prefs["remoteControl"] == "on";
                    let remote = &mut hero.subscription.remote;
                    if remote.run != run || !open {
                        return None;
                    }
                    if !on && !remote.status.is_null() {
                        *remote = Remote { run, ..Remote::default() };
                    }
                    let code = (!remote.expired(quota::now() * 1000)).then(|| remote.pairing["pairingCode"].clone());
                    Some((on, code, remote.clients.is_null()))
                });
                let Ok(Some((on, code, unread))) = wanted else { return };
                if on {
                    let mut phones = unread || round % 10 == 0;
                    let status = if round % 2 == 0 { rpc(STATUS, json!({})).await.ok() } else { None };
                    if let Some(code) = code.filter(|_| round % 2 == 1) {
                        let used = rpc(PAIRED, json!({ "pairingCode": code })).await;
                        if used.is_ok_and(|used| used["claimed"] == true) {
                            phones = true;
                            let _ = this.update(cx, |hero, cx| {
                                let remote = &mut hero.subscription.remote;
                                if remote.pairing["pairingCode"] == code {
                                    remote.pairing = Value::Null;
                                    cx.notify();
                                }
                            });
                        }
                    }
                    let clients = if phones { rpc(CLIENTS, json!({})).await.ok() } else { None };
                    let current = this.update(cx, |hero, cx| {
                        let remote = &mut hero.subscription.remote;
                        if remote.run != run {
                            return false;
                        }
                        if let Some(status) = status {
                            remote.status = status;
                        }
                        if let Some(clients) = clients {
                            remote.clients = clients;
                        }
                        // The minutes left change on their own.
                        cx.notify();
                        true
                    });
                    if !current.unwrap_or(false) {
                        return;
                    }
                }
                cx.background_executor().timer(ROUND).await;
            }
        })
        .detach();
    }

    fn pair_phone(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let remote = &mut self.subscription.remote;
        if std::mem::replace(&mut remote.busy, true) {
            return;
        }
        remote.failed = false;
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let pairing = rpc(PAIR, json!({})).await;
            let _ = this.update(cx, |hero, cx| {
                let on = hero.subscription.prefs["remoteControl"] == "on";
                let remote = &mut hero.subscription.remote;
                remote.busy = false;
                match pairing {
                    Ok(pairing) if on => {
                        let link = format!("{LINK}{}", pairing["pairingCode"].as_str().unwrap_or_default());
                        remote.modules = encode_qr_modules(&link).unwrap_or_default();
                        remote.pairing = pairing;
                    }
                    Ok(_) => {}
                    Err(_) => remote.failed = true,
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn remove_phone(&mut self, client: String, window: &mut Window, cx: &mut Context<Self>) {
        let remote = &mut self.subscription.remote;
        if !remote.removing.is_empty() {
            return;
        }
        remote.failed = false;
        remote.removing.clone_from(&client);
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let clients = rpc(REVOKE, json!({ "clientId": client })).await;
            let _ = this.update(cx, |hero, cx| {
                let remote = &mut hero.subscription.remote;
                remote.removing.clear();
                match clients {
                    Ok(clients) => remote.clients = clients,
                    Err(_) => remote.failed = true,
                }
                cx.notify();
            });
        })
        .detach();
    }
}

pub(super) fn card(ui: &Ui) -> AnyElement {
    let remote = &ui.s.remote;
    let on = ui.on("remoteControl");
    let switch = ui.toggle("remote-control", on, true, |next| {
        json!({ "remoteControl": if next { "on" } else { "off" } })
    });
    let help = format!("{} {}", ui.t("remoteHint"), ui.t("remoteLimits"));
    let note = ui.t(if on { "state_remote_on" } else { "state_remote_off" });
    let copy = ui.copy("remote-control", ui.t("remoteTitle"), true, Some(&help), Some(note.into()));
    let mut rows = vec![ui.row(copy, switch)];
    if on {
        rows.push(connection(ui));
        let phones = remote.clients.as_array().map_or(&[][..], Vec::as_slice);
        if !phones.is_empty() {
            let title = div().text_size(px(13.)).line_height(px(20.)).font_weight(FontWeight::MEDIUM);
            rows.push(div().flex().flex_col().py(px(8.)).child(title.child(ui.t("remotePaired"))).children(
                phones.iter().map(|phone| paired(ui, phone)),
            ));
        }
    }
    ui.card(None, rows)
}

/// What the connection does, the code to pair with, and what may be wrong.
fn connection(ui: &Ui) -> Div {
    let remote = &ui.s.remote;
    let status = remote.status["status"].as_str().unwrap_or("connecting");
    let error = remote.status["lastError"].as_str().unwrap_or_default();
    let phones = if status == "connected" { remote.status["phones"].as_u64().unwrap_or(0) } else { 0 };
    let mut line = ui.t(match status {
        "connected" => "remoteConnected",
        "waiting" => "remoteWaiting",
        "error" => "remoteError",
        "stopped" => "remoteStopped",
        _ => "remoteConnecting",
    }).to_owned();
    if phones > 0 {
        line += &format!(" · {}", ui.t("remotePhones").replace("{count}", &phones.to_string()));
    }
    if status == "error" && !error.is_empty() {
        line += &format!(" · {error}");
    }
    let shown = !remote.pairing.is_null();
    let pair = ui.plain(
        "remote-pair",
        ui.t(if shown { "remotePairAgain" } else { "remotePair" }),
        !remote.busy && status != "stopped",
        |hero, window, cx| hero.pair_phone(window, cx),
        ui.owner.clone(),
    );
    let text = div().flex_1().min_w(px(160.)).text_size(px(13.)).line_height(px(20.)).child(morph("remote-status", line));
    let known = remote.clients.as_array().is_some_and(|clients| !clients.is_empty());
    let advice = match status {
        "connected" if phones == 0 && known => Some("remoteOpenPairedHost"),
        "waiting" if error == "conflict" && remote.status["reconnects"].as_u64() >= Some(6) => Some("remoteConflictLong"),
        "error" if error == "unauthorized" => Some("remoteUnauthorizedHelp"),
        _ => None,
    };
    let now = quota::now() * 1000;
    div()
        .flex()
        .flex_col()
        .pb(px(8.))
        .child(ui.row(text, pair))
        .children(advice.map(|key| ui.note(ui.t(key))))
        .when(remote.failed, |body| body.child(problem(ui, "remotePairFailed")))
        .when(shown, |body| {
            body.child(if remote.expired(now) { ui.note(ui.t("remoteExpired")) } else { code(ui, now) })
        })
}

/// The code to scan, and the one to type.
fn code(ui: &Ui, now: i64) -> Div {
    let p = ui.cx.theme().palette;
    let remote = &ui.s.remote;
    let left = remote.pairing["expiresAt"].as_i64().unwrap_or(now) - now;
    let minutes = left.max(0).unsigned_abs().div_ceil(60_000);
    let manual = remote.pairing["manualCode"].as_str().map(|manual| {
        div()
            .font_family(ui.cx.theme().typography.code_family.clone())
            .text_size(px(20.))
            .line_height(px(28.))
            .text_color(p.alias_label_primary)
            .child(manual.to_owned())
    });
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(16.))
        .py(px(8.))
        .child(picture(remote.modules.clone()))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(180.))
                .gap(px(8.))
                .child(ui.note(ui.t("remotePairSteps")))
                .children(manual)
                .child(ui.note(ui.t("remoteExpires").replace("{minutes}", &minutes.to_string()))),
        )
}

/// Black on white in either theme, or a camera may not read it.
fn picture(modules: Vec<Vec<bool>>) -> impl IntoElement {
    let side = modules.len() + 2 * QUIET;
    div().flex_none().size(px(QR)).rounded(px(8.)).overflow_hidden().bg(gpui::white()).child(
        canvas(
            |_, _, _| (),
            move |bounds, (), window, _| {
                // Whole device pixels, so no seams show between the squares.
                let scale = window.scale_factor();
                let step = (f32::from(bounds.size.width) * scale / side as f32).floor() / scale;
                let edge = (f32::from(bounds.size.width) - step * side as f32) / 2.;
                let edge = (edge * scale).round() / scale;
                for (row, line) in modules.iter().enumerate() {
                    for (column, length) in runs(line) {
                        let at = |index: usize| px(edge + step * (index + QUIET) as f32);
                        let origin = bounds.origin + point(at(column), at(row));
                        let area = Bounds::new(origin, size(px(step * length as f32), px(step)));
                        window.paint_quad(fill(area, gpui::black()));
                    }
                }
            },
        )
        .size_full(),
    )
}

/// The dark stretches of a line: where each starts and how long it is.
fn runs(line: &[bool]) -> Vec<(usize, usize)> {
    let mut found: Vec<(usize, usize)> = Vec::new();
    for (index, _) in line.iter().enumerate().filter(|(_, dark)| **dark) {
        match found.last_mut() {
            Some((start, length)) if *start + *length == index => *length += 1,
            _ => found.push((index, 1)),
        }
    }
    found
}

fn paired(ui: &Ui, phone: &Value) -> Div {
    let id = phone["clientId"].as_str().unwrap_or_default().to_owned();
    let seen = phone["lastSeenAt"].as_i64().and_then(|at| figures::local(at / 1000)).map(|at| {
        ui.t("remoteLastSeen").replace("{date}", &figures::moment(at, language(ui.cx)))
    });
    let name = phone["name"].as_str().unwrap_or(ui.t("remotePhoneUnknown")).to_owned();
    let line: Vec<String> = [Some(name), phone["platform"].as_str().map(str::to_owned), seen].into_iter().flatten().collect();
    let remove = ui.plain(
        format!("remote-remove-{id}"),
        ui.t("remoteRevoke"),
        ui.s.remote.removing.is_empty(),
        move |hero, window, cx| hero.remove_phone(id.clone(), window, cx),
        ui.owner.clone(),
    );
    ui.row(div().flex_1().min_w(px(160.)).text_size(px(13.)).line_height(px(20.)).child(line.join(" · ")), remove)
}

#[test]
fn a_code_is_drawn_in_stretches_and_ends_on_time() {
    assert_eq!(runs(&[true, true, false, true]), [(0, 2), (3, 1)]);
    assert!(runs(&[false, false]).is_empty());
    let remote = Remote { pairing: json!({ "expiresAt": 1000 }), ..Remote::default() };
    assert!(!remote.expired(999) && remote.expired(1000));
    assert!(Remote::default().expired(0));
}
