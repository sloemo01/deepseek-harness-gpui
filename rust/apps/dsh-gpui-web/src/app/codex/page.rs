//! The subscription's five settings pages (client-section.jsx,
//! client-pages.jsx, client-account.jsx). A row whose preference the host does
//! not report is left out: a control appears only once its feature exists.
use super::{
    super::{
        Hero,
        settings::{CONTENT_INSET, Section},
    },
    controls::{Choice, Ui},
    settings::{
        CANCEL, MODEL, MODELS, OUT, REMOVE, REPORT, RESET_MODEL, SAVE, START, STATUS, SUBMIT,
        SWITCH, State, THRESHOLDS, budget_field, title,
    },
    figures, language, t,
};
use dsh_ui_prelude::{ActiveTheme, Catalog, icons::icon};
use gpui::{AnyElement, App, Context, Div, FontWeight, Window, div, prelude::*, px};
use serde_json::{Value, json};

const PROJECT: &str = "https://github.com/WSL043/dsh-codex-subscription";
/// Title row plus the gap above the tabs; past this the tabs stay pinned.
const HEAD: f32 = 34.;
const TABS: [(&str, &str); 5] = [
    ("start", "settingsTab_start"),
    ("models", "settingsTab_models"),
    ("tools", "settingsTab_tools"),
    ("create", "settingsTab_create"),
    ("more", "settingsTab_more"),
];

/// client-shared.js maskEmail.
pub(super) fn mask(email: &str) -> String {
    let Some((local, domain)) = email.split_once('@') else {
        return "••••".into();
    };
    let letters: Vec<char> = local.chars().collect();
    match letters.as_slice() {
        [] => format!("••@{domain}"),
        [first] | [first, _] => format!("{first}••@{domain}"),
        [first, .., last] => format!("{first}•••{last}@{domain}"),
    }
}

impl Hero {
    /// The tab strip, drawn in the page and again over it once scrolled past.
    fn subscription_tabs(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.theme().palette;
        let current = self.subscription.tab();
        let scroll = &self.subscription.tabs_scroll;
        let tabs = div()
            .id("subscription-tabs")
            .overflow_x_scroll()
            .track_scroll(scroll)
            .flex()
            .flex_none()
            .w_full()
            .gap(px(18.))
            .pt(px(6.))
            .border_b_1()
            .border_color(p.alias_border_l2)
            .bg(p.alias_bg_layer_2)
            .children(TABS.map(|(id, key)| {
                let active = id == current;
                div()
                    .id(id)
                    .flex()
                    .flex_none()
                    .items_center()
                    .h(px(34.))
                    .hit_slop(px(dsh_ui_prelude::touch::pick(0., 9.)), dsh_ui_prelude::touch::slop(34.))
                    .px(px(2.))
                    .mb(px(-1.))
                    .border_b_2()
                    .border_color(if active {
                        p.alias_label_primary.into()
                    } else {
                        gpui::transparent_black()
                    })
                    .text_size(px(14.))
                    .text_color(if active {
                        p.alias_label_primary
                    } else {
                        p.alias_label_tertiary
                    })
                    .cursor_pointer()
                    .child(t(cx, key))
                    .on_click(cx.listener(move |hero, _, window, cx| {
                        hero.open_subscription_tab(id, window, cx);
                    }))
            }));
        dsh_ui_prelude::edge_fade::strip(div().flex_none().w_full(), tabs, scroll, p.alias_bg_layer_2)
    }

    /// The pinned tab strip for the Settings viewport, when scrolled past it.
    pub(crate) fn subscription_pinned_tabs(
        &self,
        scrolled: f32,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        (self.settings.section == Section::Subscription
            && self.subscription.doc.is_none()
            && scrolled > HEAD)
            .then(|| {
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .px(px(CONTENT_INSET))
                    .occlude()
                    .bg(cx.theme().palette.alias_bg_layer_2)
                    .child(self.subscription_tabs(cx))
                    .into_any_element()
            })
    }

    pub(crate) fn subscription_page(&self, w: &Window, cx: &mut Context<Self>) -> AnyElement {
        let tabs = self.subscription_tabs(cx);
        let owner = cx.weak_entity();
        let cx: &App = cx;
        let s = &self.subscription;
        let ui = Ui { s, owner, cx };
        let p = cx.theme().palette;
        let mut page = div()
            .flex()
            .flex_col()
            .w_full()
            .text_size(px(13.))
            .text_color(p.alias_label_primary);
        if let Some(doc) = &s.doc {
            page = page.child(doc.render(
                cx.global::<Catalog>().locale(),
                w.viewport_size().height.into(),
                cx,
            ));
        }
        page = page
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(8.))
                    .h(px(HEAD))
                    .pb(px(6.))
                    .child(
                        div()
                            .text_size(px(16.))
                            .line_height(px(24.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(title(cx)),
                    )
                    .child(
                        ui.plain(
                            "codex-project",
                            "GitHub",
                            true,
                            |_, _, _| crate::platform::open_url(PROJECT),
                            ui.owner.clone(),
                        )
                        .h(px(28.))
                        .px(px(10.))
                        .rounded(px(8.))
                        .text_size(px(12.)),
                    ),
            )
            .child(div().flex_none().w_full().mb(px(8.)).child(tabs))
            .children(notices(&ui));
        let cards = match s.tab() {
            "models" => models(&ui),
            "tools" => tools(&ui),
            "create" => create(&ui),
            "more" => more(&ui),
            _ => {
                let signed_in = s.status["authenticated"] == true;
                let mut cards = vec![account(&ui)];
                cards.push(self.quota.settings_card(&ui, signed_in));
                cards.push(quota_settings(&ui));
                cards.push(features(&ui));
                cards
            }
        };
        page.children(cards).into_any_element()
    }
}

/// Failure, and the sign-in reminder on every page but the first.
fn notices(ui: &Ui) -> Vec<Div> {
    let p = ui.cx.theme().palette;
    let line = || {
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.))
            .mb(px(8.))
            .px(px(12.))
            .py(px(8.))
            .rounded(px(10.))
            .bg(p.alias_bg_module_platform)
            .line_height(px(20.))
    };
    let mut out = Vec::new();
    if !ui.s.error.is_empty() {
        out.push(
            line()
                .text_color(p.alias_state_error_primary)
                .child(ui.s.error.clone()),
        );
    }
    let link = |id: &'static str, key: &'static str| {
        div()
            .id(id)
            .flex_none()
            .underline()
            .text_color(p.alias_label_primary)
            .cursor_pointer()
            .child(ui.t(key))
    };
    if ui.s.unloaded || !ui.s.refused.is_null() {
        let owner = ui.owner.clone();
        out.push(
            line()
                .text_color(p.alias_state_error_primary)
                .child(div().min_w_0().child(ui.t("preferenceFailed")))
                .child(link("codex-save-again", "preferenceRetry").on_click(
                    move |_, window, cx| {
                        let _ = owner.update(cx, |hero, cx| hero.retry_preferences(window, cx));
                    },
                )),
        );
    }
    if ui.s.status["authenticated"] == false && ui.s.tab() != "start" {
        let owner = ui.owner.clone();
        out.push(
            line()
                .text_color(p.alias_label_secondary)
                .child(div().min_w_0().child(ui.t("needSignIn")))
                .child(
                    link("codex-go-sign-in", "needSignInGo")
                        .on_click(move |_, _, cx| {
                            let _ = owner.update(cx, |hero, cx| {
                                hero.subscription.go("start");
                                cx.notify();
                            });
                        }),
                ),
        );
    }
    out
}

/// The account status could not be read: why, another try, and a way to start
/// over (client-account.jsx AccountFailureCard).
fn unreadable(failure: &str, ui: &Ui) -> AnyElement {
    let s = ui.s;
    let retrying = s.running(STATUS);
    let idle = !s.account_busy();
    let sure = s.confirm == OUT;
    let clear = if sure { "recoveryClearConfirm" } else { "recoveryClear" };
    let mut actions = div()
        .flex()
        .flex_wrap()
        .gap(px(8.))
        .child(ui.button(
            "codex-status-retry",
            ui.t(if retrying { "accountRetrying" } else { "accountRetry" }),
            idle,
            STATUS,
            json!({}),
        ))
        .child(ui.button("codex-status-clear", ui.t(clear), idle, OUT, json!({})));
    if sure {
        let owner = ui.owner.clone();
        let cancel = ui.plain("codex-status-keep", ui.t("cancel"), idle, forget, owner);
        actions = actions.child(cancel);
    }
    ui.frame()
        .py(px(10.))
        .gap(px(8.))
        .child(super::usage_card::alert(ui, failure))
        .child(actions)
        .child(ui.note(ui.t(if sure { "recoveryClearHint" } else { "recoveryHint" })))
        .into_any_element()
}

/// What an account's last check says: the key of the state, whether signing in
/// again would help, and an error worth reading.
fn account_state(entry: Option<&Value>, busy: bool) -> (&'static str, bool, Option<&str>) {
    let Some(entry) = entry else {
        let key = if busy { "accountVerifying" } else { "accountUnverified" };
        return (key, false, None);
    };
    match entry["code"].as_str() {
        None => ("accountVerified", false, None),
        Some("resetRenewLogin" | "accountRenewSignIn" | "needSignIn") => {
            ("accountRenewSignIn", true, None)
        }
        Some("deviceLimit" | "purchaseLimit" | "accessDenied") => {
            ("accountUnverified", false, entry["error"].as_str())
        }
        Some(_) => ("accountUnverified", false, None),
    }
}

fn account(ui: &Ui) -> AnyElement {
    if let Some(failure) = &ui.s.unreadable {
        return unreadable(failure, ui);
    }
    let s = ui.s;
    let p = ui.cx.theme().palette;
    let signed_in = s.status["authenticated"] == true;
    let idle = !s.account_busy() && s.login.is_null();
    let rows = s.status["accounts"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let actions = || div().flex().flex_wrap().flex_none().items_center().gap(px(8.));
    let heading = ui.t(if s.status.is_null() {
        "accountLoading"
    } else if signed_in {
        "savedAccounts"
    } else {
        "disconnected"
    });
    let buttons = if signed_in {
        let owner = ui.owner.clone();
        let row = actions().child(ui.plain(
            "codex-add",
            ui.t("addAccount"),
            idle,
            |hero, _, cx| {
                hero.subscription.adding = true;
                hero.subscription.renew = Value::Null;
                hero.subscription.error.clear();
                cx.notify();
            },
            owner.clone(),
        ));
        if s.confirm == OUT {
            row.child(ui.button("codex-out", ui.t("signOutConfirm"), idle, OUT, json!({})))
                .child(ui.plain("codex-out-cancel", ui.t("removeCancel"), idle, forget, owner))
        } else {
            let key = if rows.len() > 1 { "signOutAll" } else { "logout" };
            row.child(ui.button("codex-out", ui.t(key), idle, OUT, json!({})))
        }
    } else if s.status.is_null() || !s.login.is_null() {
        actions()
    } else {
        sign_in(ui, rows.len(), false)
    };
    let mut card = ui
        .frame()
        .py(px(10.))
        .gap(px(12.))
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(12.))
                .child(
                    div()
                        .text_size(px(14.))
                        .line_height(px(22.))
                        .font_weight(FontWeight::MEDIUM)
                        .child(heading),
                )
                .child(buttons),
        );
    if signed_in && !rows.is_empty() {
        let mut list = div()
            .flex()
            .flex_col()
            .border_t_1()
            .border_color(p.alias_border_l2);
        for (index, row) in rows.iter().enumerate() {
            let id = &row["id"];
            let active = row["active"] == true;
            let reading = s.account_rows["accounts"]
                .as_array()
                .and_then(|rows| rows.iter().find(|usage| usage["id"] == *id));
            let name = match row["email"].as_str().filter(|email| !email.is_empty()) {
                Some(email) if s.email => email.to_owned(),
                Some(email) => mask(email),
                None => row["label"].as_str().unwrap_or_default().to_owned(),
            };
            let owner = ui.owner.clone();
            let mut main = div().flex().flex_col().items_start().min_w_0().flex_1().gap(px(2.)).py(px(6.)).child(
                div()
                    .id(("codex-email", index))
                    .flex_none()
                    .max_w_full()
                    .px(px(4.))
                    .py(px(2.))
                    .rounded(px(5.))
                    .truncate()
                    .when(active, |name| name.font_weight(FontWeight::SEMIBOLD))
                    .cursor_pointer()
                    .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                    .child(name)
                    .on_click(move |_, _, cx| {
                        let _ = owner.update(cx, |hero, cx| {
                            hero.subscription.email = !hero.subscription.email;
                            cx.notify();
                        });
                    }),
            );
            let (state, renewable, trouble) = account_state(reading, s.rows_busy);
            let dot = match state {
                "accountVerified" => p.alias_state_success_primary,
                "accountRenewSignIn" => p.alias_state_error_primary,
                _ => p.alias_label_dimmed,
            };
            let quota = (rows.len() > 1 && state == "accountVerified").then_some(reading);
            main = main.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_x(px(12.))
                    .gap_y(px(2.))
                    .px(px(4.))
                    .text_size(px(12.))
                    .line_height(px(18.))
                    .text_color(p.alias_label_secondary)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(div().size(px(8.)).rounded_full().bg(dot))
                            .child(ui.t(state)),
                    )
                    .children(trouble.map(str::to_owned))
                    .children(quota.flatten().map(|row| account_quota(row, ui)).into_iter().flatten()),
            );
            let mut side = actions();
            if renewable {
                side = side.child(ui.button(
                    format!("codex-renew-{index}"),
                    ui.t("renewAccount"),
                    idle,
                    START,
                    json!({"method":"browser","renewId":id}),
                ));
            }
            if !active {
                side = side.child(ui.button(
                    format!("codex-use-{index}"),
                    ui.t("switchAccount"),
                    idle,
                    SWITCH,
                    json!({"id":id}),
                ));
            }
            if rows.len() > 1 {
                let sure = !s.confirm.is_empty() && id == &s.confirm;
                side = side.child(ui.button(
                    format!("codex-remove-{index}"),
                    ui.t(if sure { "removeConfirm" } else { "removeAccount" }),
                    idle,
                    REMOVE,
                    json!({"id":id}),
                ));
                if sure {
                    side = side.child(ui.plain(
                        format!("codex-keep-{index}"),
                        ui.t("removeCancel"),
                        idle,
                        forget,
                        ui.owner.clone(),
                    ));
                }
            }
            list = list.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(10.))
                    .min_h(px(42.))
                    .when(index + 1 != rows.len(), |row| {
                        row.border_b_1().border_color(p.alias_border_l2)
                    })
                    .child(main)
                    .child(side),
            );
            if !s.renew.is_null() && s.renew == *id && !s.login.is_null() {
                list = list.child(progress(ui).mt(px(8.)).mb(px(10.)));
            }
        }
        card = card.child(list);
        if rows.len() > 1 {
            card = card.child(actions().child(ui.plain(
                "codex-accounts-refresh",
                ui.t(if s.rows_busy { "refreshing" } else { "refresh" }),
                idle && !s.rows_busy,
                |hero, window, cx| hero.read_account_rows(true, window, cx),
                ui.owner.clone(),
            )));
        }
        if s.adding && s.login.is_null() {
            card = card.child(flow(ui).child(sign_in(ui, rows.len(), true)));
        }
    }
    let under_row = |row: &Value| !s.renew.is_null() && row["id"] == s.renew;
    if !s.login.is_null() && !(signed_in && rows.iter().any(under_row)) {
        card = card.child(progress(ui));
    }
    card.into_any_element()
}

/// What is left in each Codex window of one account. Informational only.
fn account_quota(row: &Value, ui: &Ui) -> Vec<String> {
    let cx = ui.cx;
    let windows = row["usage"]["windows"].as_array().into_iter().flatten();
    let texts: Vec<_> = windows
        .filter(|w| w["pool"] == "codex")
        .map(|w| {
            let left = figures::percent(super::quota::remaining(w), language(cx));
            let text = t(cx, "accountQuotaLeft")
                .replace("{label}", w["label"].as_str().unwrap_or_default())
                .replace("{value}", &left);
            if w["reset"].is_null() {
                return text;
            }
            let reset = super::quota::resets_at(&w["reset"], "accountQuotaResets", cx);
            format!("{text} · {reset}")
        })
        .collect();
    if texts.is_empty() {
        return vec![t(cx, "accountQuotaNone").into()];
    }
    texts
}

fn forget(hero: &mut Hero, _: &mut Window, cx: &mut Context<Hero>) {
    hero.subscription.confirm.clear();
    hero.subscription.adding = false;
    cx.notify();
}

fn sign_in(ui: &Ui, count: usize, adding: bool) -> Div {
    let label = adding.then(|| format!("Account {}", count + 1));
    let payload = |method: &str| {
        let mut value = json!({"method":method});
        if let Some(label) = &label {
            value["label"] = json!(label);
        }
        value
    };
    let idle = !ui.s.account_busy();
    let row = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(8.))
        .child(ui.button("codex-browser", ui.t("browserLogin"), idle, START, payload("browser")))
        .child(ui.button(
            "codex-device",
            ui.t("deviceLogin"),
            idle,
            START,
            payload("device_code"),
        ));
    if adding {
        row.child(ui.plain("codex-add-cancel", ui.t("cancel"), idle, forget, ui.owner.clone()))
    } else {
        row
    }
}

fn flow(ui: &Ui) -> Div {
    let p = ui.cx.theme().palette;
    div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .px(px(14.))
        .py(px(12.))
        .rounded(px(10.))
        .bg(p.alias_bg_module_platform)
        .line_height(px(20.))
        .text_color(p.alias_label_secondary)
}

fn progress(ui: &Ui) -> Div {
    let login = &ui.s.login;
    let id = json!({"id":login["id"]});
    let mut box_ = flow(ui);
    let mut actions = div().flex().flex_wrap().items_center().gap(px(8.));
    if let Some(url) = login["authUrl"]
        .as_str()
        .or_else(|| login["deviceCode"]["verificationUri"].as_str())
        .filter(|url| url.starts_with("https://auth.openai.com/"))
    {
        let url = url.to_owned();
        actions = actions.child(ui.plain(
            "codex-open-login",
            ui.t("openLogin"),
            true,
            move |_, _, _| crate::platform::open_url(&url),
            ui.owner.clone(),
        ));
    }
    if let Some(code) = login["deviceCode"]["userCode"].as_str() {
        box_ = box_.child(ui.t("deviceHint")).child(
            div()
                .font_family(ui.cx.theme().typography.code_family.clone())
                .text_size(px(16.))
                .line_height(px(22.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(ui.cx.theme().palette.alias_label_primary)
                .child(code.to_owned()),
        );
    }
    if login["prompt"].is_object() {
        box_ = box_
            .child(ui.t("manualCode"))
            .child(ui.field(ui.s.manual.clone()));
        actions = actions.child(ui.button(
            "codex-submit",
            ui.t("submit"),
            (ui.s.manual.as_ref()).is_some_and(|i| !i.read(ui.cx).value().trim().is_empty()),
            SUBMIT,
            id.clone(),
        ));
    } else {
        let renewing = !ui.s.renew.is_null();
        box_ = box_.child(ui.t(if renewing { "renewAccountHint" } else { "waiting" }));
        if renewing && login["deviceCode"].is_null() {
            actions = actions.child(ui.button(
                "codex-renew-device",
                ui.t("deviceLogin"),
                true,
                START,
                json!({"method":"device_code","renewId":ui.s.renew}),
            ));
        }
    }
    box_.child(actions.child(ui.button("codex-cancel", ui.t("cancel"), true, CANCEL, id)))
}

fn quota_settings(ui: &Ui) -> AnyElement {
    if ui.s.prefs.is_null() {
        return div().into_any_element();
    }
    let hidden = !ui.on("quickQuotaMode");
    let forecast = ui.s.prefs["quickQuotaMode"] == "forecast";
    let mut rows = vec![
        ui.choice_row(
            "quickQuotaMode",
            "quickQuotaSetting",
            forecast.then_some("quickQuotaForecastHint"),
            None,
            false,
            true,
        ),
        ui.choice_row(
            "quotaAlerts",
            "quotaAlerts",
            Some("quotaAlertsHint"),
            hidden.then(|| ui.t("quotaAlertsNeedDisplay").into()),
            false,
            !hidden,
        ),
    ];
    if ui.s.prefs["quotaAlerts"] == "custom" {
        for field in THRESHOLDS {
            let wrong = ui.s.fields.get(field).is_some_and(|field| field.invalid);
            let entry = div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(6.))
                .child(ui.saving_field(field).w(px(72.)))
                .child("%");
            rows.push(
                ui.row(ui.copy(field, ui.t(field), false, None, None), entry)
                    .when(wrong, |row| row.child(problem(ui, "quotaThresholdInvalid").w_full())),
            );
        }
    }
    rows.push(ui.switch_row(
        "autoQuotaRetry",
        "autoQuotaRetry",
        "autoQuotaRetryHint",
        if ui.on("autoQuotaRetry") {
            "state_autoQuotaRetry_on"
        } else {
            "state_autoQuotaRetry_off"
        },
    ));
    if ui.has("accountFailover") {
        rows.push(ui.switch_row(
            "accountFailover",
            "accountFailover",
            "accountFailoverHint",
            if ui.on("accountFailover") {
                "state_accountFailover_on"
            } else {
                "state_accountFailover_off"
            },
        ));
    }
    ui.card(Some(ui.t("quotaSettingsTitle")), rows)
}

/// What is wrong with the field above, in small print.
pub(super) fn problem(ui: &Ui, key: &'static str) -> Div {
    ui.note(ui.t(key))
        .text_color(ui.cx.theme().palette.alias_state_error_primary)
}

/// One feature: a sentence, its switch or status, and a way to its page.
#[allow(clippy::too_many_arguments)]
fn feature(
    ui: &Ui,
    id: &'static str,
    title: &'static str,
    summary: &'static str,
    beta: bool,
    control: AnyElement,
    page: &'static str,
) -> Div {
    let p = ui.cx.theme().palette;
    let owner = ui.owner.clone();
    ui.row(
        ui.copy(id, ui.t(title), beta, None, Some(ui.t(summary).into())),
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(12.))
            .child(control)
            .child(
                div()
                    .id(id)
                    .flex()
                    .size(px(28.))
                    .items_center()
                    .justify_center()
                    .rounded(px(8.))
                    .cursor_pointer()
                    .hover(move |style| style.bg(p.alias_bg_module_platform))
                    .child(
                        icon("chevron-right-outline")
                            .size(14.)
                            .color(p.alias_label_secondary),
                    )
                    .on_click(move |_, window, cx| {
                        let _ = owner.update(cx, |hero, cx| {
                            hero.open_subscription_tab(page, window, cx);
                        });
                    }),
            ),
    )
}

fn features(ui: &Ui) -> AnyElement {
    if ui.s.prefs.is_null() {
        return div().into_any_element();
    }
    let images = ui.on("imageGeneration") || ui.on("imageEditing");
    let status = format!(
        "{} · {}",
        match super::web::search_mode(&ui.s.prefs) {
            "dsh" => "DSH",
            "codex" => "Codex",
            _ => ui.t("searchAuto"),
        },
        ui.t(match ui.s.prefs["searchMode"].as_str() {
            Some("cached") => "searchMode_cached",
            Some("disabled") => "searchMode_disabled",
            _ => "searchMode_live",
        })
    );
    let mut rows = vec![
        feature(
            ui,
            "codex-feature-search",
            "featureSearchTitle",
            "featureSearchSummary",
            false,
            div()
                .text_size(px(12.))
                .text_color(ui.cx.theme().palette.alias_label_secondary)
                .child(status)
                .into_any_element(),
            "tools",
        ),
        feature(
            ui,
            "codex-feature-image",
            "featureImageTitle",
            "featureImageSummary",
            false,
            ui.toggle("feature-image", images, true, |next| {
                json!({"imageGeneration":next,"imageEditing":next})
            })
            .into_any_element(),
            "create",
        ),
    ];
    if ui.has("connectors") {
        rows.push(feature(
            ui,
            "codex-feature-connectors",
            "featureConnectorsTitle",
            "featureConnectorsSummary",
            false,
            ui.toggle("feature-connectors", ui.on("connectors"), true, |next| {
                json!({"connectors":if next { "read" } else { "off" }})
            })
            .into_any_element(),
            "tools",
        ));
    }
    if ui.has("imageSketch") {
        let on = ui.on("imageSketch");
        rows.push(feature(
            ui,
            "codex-feature-sketch",
            "featureSketchTitle",
            if images || on {
                "featureSketchSummary"
            } else {
                "featureSketchNeedsImages"
            },
            true,
            ui.toggle("feature-sketch", on, images || on, |next| {
                json!({"imageSketch":next})
            })
            .into_any_element(),
            "create",
        ));
    }
    if ui.has("voiceCall") {
        rows.push(feature(
            ui,
            "codex-feature-voice",
            "featureVoiceTitle",
            "featureVoiceSummary",
            false,
            ui.toggle("feature-voice", ui.on("voiceCall"), true, |next| {
                json!({"voiceCall":if next { "on" } else { "off" }})
            })
            .into_any_element(),
            "more",
        ));
    }
    if ui.has("remoteControl") {
        rows.push(feature(
            ui,
            "codex-feature-remote",
            "featureRemoteTitle",
            "featureRemoteSummary",
            true,
            ui.toggle("feature-remote", ui.on("remoteControl"), true, |next| {
                json!({"remoteControl":if next { "on" } else { "off" }})
            })
            .into_any_element(),
            "more",
        ));
    }
    ui.card(Some(ui.t("featureOverviewTitle")), rows)
}

/// A switch per model that shows or hides it in the composer's picker.
fn picker_models(ui: &Ui) -> Option<Div> {
    let s = ui.s;
    if s.models.is_empty() {
        return None;
    }
    let hidden: Vec<String> = s.prefs["disabledModels"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|id| id.as_str().map(str::to_owned))
        .collect();
    let shown = s.models.iter().filter(|(id, _)| !hidden.contains(id)).count();
    let p = ui.cx.theme().palette;
    let mut list = div()
        .flex()
        .flex_col()
        .border_t_1()
        .border_color(p.alias_border_l2)
        .child(ui.fold(
            "codex-picker-models",
            ui.t("pickerModelsTitle"),
            format!("{shown} / {}", s.models.len()),
            false,
        ));
    if s.open.contains("codex-picker-models") {
        list = list
            .child(ui.note(ui.t("pickerModelsHint")))
            .children(s.models.iter().map(|(id, name)| {
                let shown = !hidden.contains(id);
                let (id, hidden) = (id.clone(), hidden.clone());
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.))
                    .min_h(px(36.))
                    .text_size(px(13.))
                    .child(div().min_w_0().child(dsh_ui_prelude::components::truncated(name.clone())))
                    .child(ui.toggle(format!("model-{id}"), shown, true, move |show| {
                        json!({"disabledModels":with_model(&hidden, &id, show)})
                    }))
            }));
    }
    Some(list.pb(px(4.)))
}

/// The hidden list after showing or hiding one model; the oldest entries give
/// way to keep it within what the host accepts.
fn with_model(hidden: &[String], id: &str, show: bool) -> Vec<String> {
    let mut list: Vec<String> = hidden.iter().filter(|other| *other != id).cloned().collect();
    if !show {
        list.push(id.to_owned());
    }
    let extra = list.len().saturating_sub(100);
    list.split_off(extra)
}

fn models(ui: &Ui) -> Vec<AnyElement> {
    let s = ui.s;
    if s.prefs.is_null() {
        return Vec::new();
    }
    let p = ui.cx.theme().palette;
    let signed_in = s.status["authenticated"] == true;
    let loading = s.running(MODELS);
    let (status, wrong) = catalog_state(&s.catalog, loading, s.catalog_failed);
    let head = div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(12.))
        .pt(px(8.))
        .pb(px(2.))
        .child(
            div()
                .flex_none()
                .text_size(px(14.))
                .line_height(px(20.))
                .font_weight(FontWeight::MEDIUM)
                .child(ui.t("modelsSectionTitle")),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(12.))
                .line_height(px(18.))
                .text_color(if wrong {
                    p.alias_state_error_primary
                } else {
                    p.alias_label_tertiary
                })
                .child(ui.t(status)),
        )
        .when(signed_in || status != "catalogSignedOut", |row| {
            row.child(
                ui.button(
                    "codex-models-refresh",
                    ui.t(if loading { "refreshing" } else { "catalogRefresh" }),
                    !loading,
                    MODELS,
                    json!({}),
                )
                .h(px(28.))
                .px(px(10.))
                .rounded(px(8.))
                .text_size(px(12.)),
            )
        });
    let managed = s.provider == "openai-codex";
    let mut choices = vec![Choice {
        label: ui.t("defaultModelReset").into(),
        disabled: !s.reset_available,
        divided: !s.models.is_empty(),
        method: RESET_MODEL,
        payload: json!({}),
        ..Default::default()
    }];
    choices.extend(s.models.iter().map(|(id, name)| Choice {
        label: name.clone(),
        selected: managed && *id == s.current,
        method: MODEL,
        payload: json!({"model":id}),
        ..Default::default()
    }));
    if s.running(MODEL) || s.running(RESET_MODEL) || s.models.is_empty() && !s.reset_available {
        choices.clear();
    }
    let known = s.models.iter().find(|(id, _)| *id == s.current);
    let current = known.map_or(s.current.as_str(), |(_, name)| name);
    let unknown = ui.t("defaultModelUnknown");
    let or = |text: &'static str, value: &str| {
        if value.is_empty() { text.to_owned() } else { value.to_owned() }
    };
    let mut help = if s.models.is_empty() {
        ui.t("defaultModelNoCatalog").to_owned()
    } else if managed {
        ui.t("defaultModelHint").to_owned()
    } else {
        let value = match s.provider.as_str() {
            "" => unknown.to_owned(),
            provider => format!("{provider} / {}", or(unknown, &s.current)),
        };
        ui.t("defaultModelFollowHint").replace("{value}", &value)
    };
    if s.reset_available {
        help = format!("{help} {}", ui.t("defaultModelResetHint"));
    }
    // DSH's own default is named here; a subscription model is in the menu.
    let note = (!managed && !s.provider.is_empty())
        .then(|| ui.t("defaultModelCurrent").replace("{value}", &or(unknown, &s.current)));
    let effort = s.prefs["defaultReasoningEffort"].as_str().unwrap_or("auto");
    let efforts = super::settings::options("defaultReasoningEffort");
    let has_ultra = s.catalog["ultraModels"]
        .as_array()
        .is_some_and(|models| !models.is_empty());
    let mut effort_help = ui.t("defaultReasoningEffortHint").to_owned();
    if has_ultra {
        effort_help = format!("{effort_help} {}", ui.t("defaultUltraHint"));
    }
    let first = ui
        .frame()
        .child(head)
        .child(
            ui.row(
                ui.copy(
                    "default-model",
                    ui.t("defaultModelTitle"),
                    false,
                    Some(&help),
                    note,
                ),
                ui.dropdown(
                    "defaultModel",
                    if !managed || current.is_empty() {
                        ui.t("defaultModelFollow")
                    } else {
                        current
                    },
                    choices,
                ),
            )
            .border_b_1()
            .border_color(p.alias_border_l2),
        )
        .child(
            ui.row(
                ui.copy(
                    "default-effort",
                    ui.t("defaultReasoningEffort"),
                    false,
                    Some(&effort_help),
                    None,
                ),
                ui.dropdown(
                    "defaultReasoningEffort",
                    efforts
                        .iter()
                        .find(|(id, _)| *id == effort)
                        .map_or("", |(_, key)| ui.t(key)),
                    efforts
                        .iter()
                        .filter(|(id, _)| *id != "ultra" || has_ultra)
                        .map(|&(id, key)| Choice {
                            label: ui.t(key).into(),
                            selected: id == effort,
                            method: SAVE,
                            payload: json!({"patch":{"defaultReasoningEffort":id}}),
                            ..Default::default()
                        })
                        .collect(),
                ),
            ),
        )
        .children(picker_models(ui));
    let ultrafast = s.catalog["ultrafastModels"].as_array().is_some_and(|ids| !ids.is_empty());
    let mut speed_help = ui.t("speedFastHint").to_owned();
    if ultrafast {
        speed_help = format!("{speed_help} · {}", ui.t("speedUltrafastHint"));
    }
    let mut composer = vec![
        ui.row(
            ui.copy("speedMode", ui.t("defaultSpeedTitle"), false, Some(&speed_help), None),
            ui.segments("speedMode", true),
        ),
        ui.choice_row("speedShortcut", "speedShortcutTitle", None, None, false, true),
    ];
    if ui.has("composerPredictions") {
        let mut help = ui.t("composerPredictionsHint").to_owned();
        if !s.predictors.is_empty() {
            help += "\n\n";
            help += &ui.t("composerPredictionModels").replace("{models}", &s.predictors);
        }
        composer.push(ui.row(
            ui.copy(
                "predictions",
                ui.t("composerPredictions"),
                true,
                Some(&help),
                Some(
                    ui.t(if ui.on("composerPredictions") {
                        "state_predictions_on"
                    } else {
                        "state_predictions_off"
                    })
                    .into(),
                ),
            ),
            ui.toggle("predictions", ui.on("composerPredictions"), true, |next| {
                json!({"composerPredictions":if next { "on" } else { "off" }})
            }),
        ));
    }
    let answer = vec![
        ui.choice_row(
            "reasoningSummary",
            "reasoningSummary",
            Some("reasoningSummaryHint"),
            None,
            false,
            true,
        ),
        ui.choice_row(
            "outputVerbosity",
            "verbosityTitle",
            Some("verbosityPageHint"),
            None,
            false,
            true,
        ),
        ui.choice_row(
            "inputImageDetail",
            "inputImageDetail",
            Some("inputImageDetailHint"),
            None,
            false,
            true,
        ),
        div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .py(px(8.))
            .child(ui.t("customInstructionsTitle"))
            .child(ui.note(ui.t("customInstructionsHint")))
            .children(instructions(ui)),
    ];
    let mut advanced = ui.frame().py_0().child(ui.fold(
        "codex-advanced",
        ui.t("advancedTitle"),
        ui.t("advancedSummary").into(),
        true,
    ));
    if s.open.contains("codex-advanced") {
        advanced = advanced
            .child(context(ui))
            .child(reasoning_cache(ui).border_b_1().border_color(p.alias_border_l2))
            .children([
                ui.choice_row(
                    "retryPolicy",
                    "retryPolicy",
                    Some("retryPolicyHint"),
                    None,
                    false,
                    true,
                )
                .border_b_1()
                .border_color(p.alias_border_l2),
                ui.choice_row(
                    "streamIdleTimeoutMinutes",
                    "streamIdleTimeoutTitle",
                    Some("streamIdleTimeoutHint"),
                    None,
                    false,
                    true,
                )
                .border_b_1()
                .border_color(p.alias_border_l2),
                ui.choice_row(
                    "connectionMode",
                    "connectionTitle",
                    Some("connectionHint"),
                    (ui.s.prefs["compactionMode"] == "cloud"
                        && ui.s.prefs["connectionMode"] == "websocket")
                        .then(|| ui.t("state_connection_cloud").into()),
                    true,
                    true,
                )
                .border_b_1()
                .border_color(p.alias_border_l2),
                cloud_compaction(ui).border_b_1().border_color(p.alias_border_l2),
                ui.choice_row(
                    "reviewModel",
                    "reviewModelTitle",
                    Some("reviewModelHint"),
                    None,
                    true,
                    true,
                ),
            ]);
    }
    vec![
        first.into_any_element(),
        ui.card(Some(ui.t("composerSettingsTitle")), composer),
        ui.card(Some(ui.t("answerStyleTitle")), answer),
        advanced.into_any_element(),
    ]
}

/// Why the saved reasoning cache choice has no effect now
/// (client-preferences.jsx:94-95).
fn cache_pause(prefs: &Value) -> Option<&'static str> {
    if prefs["compactionMode"] == "cloud" {
        Some("reasoningCacheCloud")
    } else if prefs["retryPolicy"] == "unlimited" {
        Some("reasoningCacheRetry")
    } else {
        None
    }
}
fn reasoning_cache(ui: &Ui) -> Div {
    let on = ui.on("reasoningCache");
    let pause = cache_pause(&ui.s.prefs);
    let note = pause.unwrap_or(if on { "state_reasoningCache_on" } else { "state_reasoningCache_off" });
    ui.row(
        ui.copy(
            "reasoningCache",
            ui.t("reasoningCache"),
            false,
            Some(ui.t("reasoningCacheHint")),
            Some(ui.t(note).into()),
        ),
        ui.toggle("reasoningCache", on, on || pause.is_none(), |next| {
            json!({"reasoningCache":if next { "on" } else { "off" }})
        }),
    )
}

fn cloud_compaction(ui: &Ui) -> Div {
    let on = ui.s.prefs["compactionMode"] == "cloud";
    let state = if on { "state_compaction_on" } else { "state_compaction_off" };
    ui.row(
        ui.copy(
            "compactionMode",
            ui.t("compactionTitle"),
            true,
            Some(ui.t("compactionHint")),
            Some(ui.t(state).into()),
        ),
        ui.toggle("compactionMode", on, true, |next| {
            json!({"compactionMode":if next { "cloud" } else { "dsh" }})
        }),
    )
}

/// How the model list came about (client-preferences.jsx ModelCatalogStatus), and
/// whether that is a failure.
fn catalog_state(catalog: &Value, loading: bool, failed: bool) -> (&'static str, bool) {
    let status = &catalog["catalogStatus"];
    let online = status["source"] == "online";
    let cached = status["source"] == "cached";
    let failed = failed || status["refresh"] == "failed";
    let key = if loading {
        "catalogLoading"
    } else if status["timeout"] == true {
        if cached || online { "catalogCachedTimeout" } else { "catalogTimeout" }
    } else if failed && cached {
        "catalogCachedFailed"
    } else if failed && !online {
        "catalogFailed"
    } else if online {
        "catalogOnline"
    } else if cached {
        "catalogCached"
    } else {
        "catalogSignedOut"
    };
    (key, failed && !online && !loading)
}

/// Three or more lines of text, saved with a button once they differ.
fn instructions(ui: &Ui) -> Option<Div> {
    const LIMIT: usize = 1500;
    let (input, _) = ui.s.instructions.as_ref()?;
    let text = input.read(ui.cx).draft().text().to_owned();
    let size = text.encode_utf16().count();
    let owner = ui.owner.clone();
    let save = ui.plain(
        "codex-instructions-save",
        ui.t("customInstructionsSave"),
        size <= LIMIT && ui.s.prefs["customInstructions"] != text.as_str(),
        move |hero, window, cx| {
            let patch = json!({"patch":{"customInstructions":text}});
            hero.save_subscription(patch, window, cx);
        },
        owner,
    );
    let body = ui
        .field(Some(input.clone()))
        .id("codex-instructions")
        .min_h(px(74.))
        .max_h(px(240.))
        .overflow_y_scroll()
        .line_height(px(20.));
    let over = (size > LIMIT).then(|| {
        ui.note(format!("{size} / {LIMIT}"))
            .text_color(ui.cx.theme().palette.alias_state_error_primary)
    });
    let foot = div().flex().items_center().justify_end().gap(px(12.)).children(over).child(save);
    Some(div().flex().flex_col().gap(px(6.)).child(body).child(foot))
}

/// A context size in thousands or millions of tokens (settings-contract.js
/// formatContextWindow).
fn context_size(tokens: u64) -> String {
    if tokens >= 1_000_000 {
        let millions = format!("{:.2}", tokens as f64 / 1e6);
        format!("{}M", millions.trim_end_matches('0').trim_end_matches('.'))
    } else {
        format!("{}K", (tokens as f64 / 1000.).round())
    }
}

/// Context budget mode and, in custom mode, one field per model.
fn context(ui: &Ui) -> Div {
    let s = ui.s;
    let p = ui.cx.theme().palette;
    let mode = s.prefs["contextMode"].as_str().unwrap_or("standard");
    let modes = super::settings::options("contextMode");
    let (hint, note) = match mode {
        "extended" => ("contextExtendedHint", "contextState_extended"),
        "custom" => ("contextCustomHint", "contextState_custom"),
        _ => ("contextStandardHint", "contextState_standard"),
    };
    let mut body = div()
        .flex()
        .flex_col()
        .border_b_1()
        .border_color(p.alias_border_l2)
        .child(ui.row(
            ui.copy(
                "context",
                ui.t("contextTitle"),
                false,
                Some(ui.t(hint)),
                Some(ui.t(note).into()),
            ),
            ui.dropdown(
                "contextMode",
                modes
                    .iter()
                    .find(|(id, _)| *id == mode)
                    .map_or("", |(_, key)| ui.t(key)),
                modes
                    .iter()
                    .map(|&(id, key)| Choice {
                        label: ui.t(key).into(),
                        selected: id == mode,
                        method: SAVE,
                        payload: json!({"patch":{"contextMode":id}}),
                        ..Default::default()
                    })
                    .collect(),
            ),
        ));
    if mode != "custom" || s.budgets.is_empty() {
        return body;
    }
    // Fixed sizes come last.
    for row in (s.budgets.iter().filter(|row| !row.fixed)).chain(s.budgets.iter().filter(|row| row.fixed)) {
        let size = context_size(row.maximum);
        let range = if row.fixed {
            ui.t("contextFixed").replace("{value}", &size)
        } else {
            ui.t("contextMaximum")
                .replace("{minimum}", &row.minimum().to_string())
                .replace("{value}", &row.maximum.to_string())
        };
        let control = if row.fixed {
            ui.note(size)
        } else {
            ui.saving_field(&budget_field(&row.key)).w(px(120.))
        };
        body = body.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.))
                .min_h(px(42.))
                .border_t_1()
                .border_color(p.alias_border_l2)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .min_w_0()
                        .text_size(px(12.))
                        .line_height(px(18.))
                        .font_weight(FontWeight::MEDIUM)
                        .child(row.label.clone())
                        .child(ui.note(range).text_size(px(11.)).font_weight(FontWeight::NORMAL)),
                )
                .child(control.flex_none()),
        );
    }
    body
}

fn tools(ui: &Ui) -> Vec<AnyElement> {
    let s = ui.s;
    if s.prefs.is_null() {
        return Vec::new();
    }
    let mut cards = Vec::new();
    if ui.has("otherModels") {
        let on = ui.on("otherModels");
        cards.push(ui.card(
            None,
            vec![ui.row(
                ui.copy(
                    "other-models",
                    ui.t("otherModelsTitle"),
                    false,
                    Some(ui.t("otherModelsHint")),
                    Some(
                        ui.t(if on {
                            "state_otherModels_on"
                        } else {
                            "state_otherModels_off"
                        })
                        .into(),
                    ),
                ),
                ui.toggle("other-models", on, true, |next| {
                    json!({"otherModels":if next { "on" } else { "off" }})
                }),
            )],
        ));
    }
    let mut search = vec![super::web::search_source(ui)];
    if super::web::search_mode(&s.prefs) != "dsh" {
        let domains = s.prefs["searchDomains"].as_array().map_or(0, Vec::len);
        let mut summary = ui
            .t(match s.prefs["searchMode"].as_str() {
                Some("cached") => "searchMode_cached",
                Some("disabled") => "searchMode_disabled",
                _ => "searchMode_live",
            })
            .to_owned();
        if domains > 0 {
            summary += &format!(" · {domains} {}", ui.t("searchDomainCount"));
        }
        let mut options = div().flex().flex_col().child(ui.fold(
            "codex-search-options",
            ui.t("searchOptions"),
            summary,
            false,
        ));
        if s.open.contains("codex-search-options") {
            options = options
                .child(ui.choice_row(
                    "searchMode",
                    "searchMode",
                    Some("searchModeHint"),
                    None,
                    false,
                    true,
                ))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .py(px(8.))
                        .child(ui.t("searchDomains"))
                        .child(ui.note(ui.t("searchDomainsHint")))
                        .child(ui.saving_field("searchDomains"))
                        .when(
                            s.fields.get("searchDomains").is_some_and(|field| field.invalid),
                            |body| body.child(problem(ui, "searchDomainsInvalid")),
                        ),
                );
        }
        search.push(options);
    }
    cards.push(ui.card(None, search));
    cards.push(super::web::reading(ui));
    if ui.has("connectors") {
        cards.push(super::web::connectors(ui));
    }
    if ui.has("subagentBackend") {
        cards.push(super::subtasks::card(ui));
    }
    cards
}

// image-models.js:3–22. The host checks every choice again.
const IMAGE_MODELS: [&str; 5] = [
    "gpt-image-2",
    "gpt-image-2.5-flare",
    "gpt-image-2.5-sunburst",
    "gpt-image-2.6-flare",
    "gpt-image-2.6-sunburst",
];

/// `gpt-image-2.5-flare` as "GPT Image 2.5 Flare".
fn image_model(id: &str) -> String {
    id.replace("gpt-image-", "GPT Image ")
        .replace("-flare", " Flare")
        .replace("-sunburst", " Sunburst")
}

fn image_quality_name(quality: &str) -> &'static str {
    match quality {
        "low" => "imageQuality_low",
        "medium" => "imageQuality_medium",
        "high" => "imageQuality_high",
        "xhigh" => "imageQuality_xhigh",
        "max" => "imageQuality_max",
        _ => "imageQuality_auto",
    }
}

fn create(ui: &Ui) -> Vec<AnyElement> {
    if ui.s.prefs.is_null() {
        return Vec::new();
    }
    let pick = |on: bool, yes: &'static str, no: &'static str| if on { yes } else { no };
    let mut images = vec![
        ui.switch_row(
            "imageGeneration",
            "imageGenerationRow",
            "imageGenerationRowHint",
            pick(
                ui.on("imageGeneration"),
                "state_imageGeneration_on",
                "state_imageGeneration_off",
            ),
        ),
        ui.switch_row(
            "imageEditing",
            "imageEditingRow",
            "imageEditingRowHint",
            pick(
                ui.on("imageEditing"),
                "state_imageEditing_on",
                "state_imageEditing_off",
            ),
        ),
    ];
    images.push(ui.switch_row(
        "imageShortcut",
        "imageShortcutRow",
        "imageShortcutRowHint",
        if !ui.on("imageShortcut") && !ui.on("imageGeneration") && !ui.on("imageEditing") {
            "imageShortcutNeedsImages"
        } else {
            pick(
                ui.on("imageShortcut"),
                "state_imageShortcut_on",
                "state_imageShortcut_off",
            )
        },
    ));
    let browsing = ui.on("imageViewer") && ui.on("imageAnnotations");
    images.push(ui.row(
        ui.copy(
            "imageViewer",
            ui.t("imageViewerRow"),
            false,
            Some(ui.t("imageViewerRowHint")),
            Some(ui.t(pick(browsing, "state_imageViewer_on", "state_imageViewer_off")).into()),
        ),
        ui.toggle("imageViewer", browsing, true, |next| {
            json!({"imageViewer":next,"imageAnnotations":next})
        }),
    ));
    let drawing = ui.on("imageGeneration") || ui.on("imageEditing");
    let model = ui.s.prefs["imageModel"].as_str().unwrap_or(IMAGE_MODELS[0]);
    let quality = ui.s.prefs["imageQuality"].as_str().unwrap_or("auto");
    let mut advanced = div().flex().flex_col().child(ui.fold(
        "imageAdvanced",
        ui.t("imageAdvancedTitle"),
        if drawing {
            format!("{} · {}", image_model(model), ui.t(image_quality_name(quality)))
        } else {
            ui.t("imageCapability_off").to_owned()
        },
        false,
    ));
    if ui.s.open.contains("imageAdvanced") {
        let save = |label: String, selected: bool, patch: Value| Choice {
            label,
            selected,
            method: SAVE,
            payload: json!({"patch":patch}),
            ..Default::default()
        };
        // A quality belongs to its model, so another model starts at auto.
        let models = IMAGE_MODELS.iter().map(|id| {
            let label = if *id == IMAGE_MODELS[0] {
                image_model(id)
            } else {
                format!("{} · {}", image_model(id), ui.t("imageExperimental"))
            };
            save(label, *id == model, json!({"imageModel":id,"imageQuality":"auto"}))
        });
        let qualities = ["auto", "low", "medium", "high", "xhigh", "max"]
            .into_iter()
            .filter(|id| model != IMAGE_MODELS[0] || !matches!(*id, "xhigh" | "max"))
            .map(|id| {
                save(
                    ui.t(image_quality_name(id)).into(),
                    id == quality,
                    json!({"imageQuality":id}),
                )
            });
        let (models, qualities) = if drawing {
            (models.collect(), qualities.collect())
        } else {
            (Vec::new(), Vec::new())
        };
        advanced = advanced
            .child(ui.row(
                ui.copy(
                    "imageModel",
                    ui.t("imageModel"),
                    false,
                    Some(ui.t("imageModelHint")),
                    None,
                ),
                ui.dropdown("codex-image-model", &image_model(model), models),
            ))
            .child(ui.row(
                ui.copy("imageQuality", ui.t("imageQuality"), false, None, None),
                ui.dropdown("codex-image-quality", ui.t(image_quality_name(quality)), qualities),
            ));
    }
    images.push(advanced);
    let mut cards = vec![ui.card(Some(ui.t("imageSettings")), images)];
    if ui.has("imageSketch") {
        cards.push(sketching(ui, drawing));
    }
    cards
}

/// The board and who may draw on it (client-pages.jsx:279–285).
fn sketching(ui: &Ui, images: bool) -> AnyElement {
    let (board, agent) = (ui.on("imageSketch"), ui.on("imageSketchAgent"));
    let board_note = match (images, board) {
        (false, _) => "featureSketchNeedsImages",
        (true, true) => "state_sketchBoard_on",
        (true, false) => "state_sketchBoard_off",
    };
    let agent_note = match (board, agent) {
        (false, _) => "sketchAgentNeedsBoard",
        (true, true) => "state_sketchAgent_on",
        (true, false) => "state_sketchAgent_off",
    };
    ui.card(
        Some(ui.t("creativeSketch")),
        vec![
            ui.row(
                ui.copy(
                    "imageSketch",
                    ui.t("featureSketchTitle"),
                    true,
                    images.then(|| ui.t("sketchBoardRowHint")),
                    Some(ui.t(board_note).into()),
                ),
                ui.toggle("imageSketch", board, images || board, |next| json!({"imageSketch":next})),
            ),
            ui.row(
                ui.copy(
                    "imageSketchAgent",
                    ui.t("sketchAgentRow"),
                    false,
                    Some(ui.t("sketchAgentRowHint")),
                    Some(ui.t(agent_note).into()),
                ),
                ui.toggle("imageSketchAgent", agent, board, |next| json!({"imageSketchAgent":next})),
            ),
        ],
    )
}

fn more(ui: &Ui) -> Vec<AnyElement> {
    let p = ui.cx.theme().palette;
    let mut card = ui.frame().py(px(10.)).child(
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .child(ui.copy(
                "diagnostics",
                ui.t("diagnostics"),
                false,
                None,
                Some(ui.t("diagnosticsHint").into()),
            ))
            .child(ui.button(
                "codex-report",
                ui.t(if ui.s.running(REPORT) {
                    "diagnosticsLoading"
                } else {
                    "diagnosticsLoad"
                }),
                !ui.s.running(REPORT),
                REPORT,
                json!({}),
            )),
    );
    if let Some(report) = &ui.s.report {
        card = card
            .gap(px(10.))
            .border_color(p.alias_border_l2)
            .child(super::diagnostics::actions(report, ui));
    }
    let phones = ui.has("remoteControl").then(|| super::remote::card(ui));
    let voice = ui.has("voiceCall").then(|| super::voice::card(ui));
    phones.into_iter().chain(voice).chain([card.into_any_element(), storage(ui)]).collect()
}

/// What the forecast keeps on disk, and a way to empty it (client-storage.jsx).
fn storage(ui: &Ui) -> AnyElement {
    const SURE: &str = "storage";
    let s = ui.s;
    let p = ui.cx.theme().palette;
    let lang = language(ui.cx);
    let kib = |key: &str| Some(s.storage[key].as_f64()? / 1024.);
    let size = match kib("bytes").zip(kib("limit")) {
        Some((used, limit)) => format!(
            "{} / {} KiB",
            figures::number(used, 1, lang),
            figures::number(limit, 1, lang)
        ),
        None if s.storage_failed => String::new(),
        None => ui.t("storageLoading").into(),
    };
    let idle = !s.storage_busy;
    let owner = || ui.owner.clone();
    let stored = s.storage["bytes"].as_u64().unwrap_or(0) > 0;
    let head = div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(px(12.))
        .child(ui.copy(
            "storage",
            ui.t("storageForecast"),
            false,
            Some(ui.t("storageHint")),
            Some(size),
        ))
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(px(8.))
                .child(ui.plain(
                    "codex-storage-refresh",
                    ui.t("runtimeRefresh"),
                    idle,
                    |hero, window, cx| hero.read_storage(false, window, cx),
                    owner(),
                ))
                .child(ui.plain(
                    "codex-storage-clear",
                    ui.t("storageClear"),
                    idle && stored,
                    |hero, _, cx| {
                        hero.subscription.confirm = SURE.into();
                        cx.notify();
                    },
                    owner(),
                )),
        );
    let mut card = ui.frame().py(px(10.)).gap(px(8.)).child(head);
    if let Some((used, limit)) = kib("bytes").zip(kib("limit")) {
        let full = (used / limit * 100.).min(100.);
        card = card.child(super::quota::meter(full, p.alias_label_secondary, ui.cx));
    }
    if s.confirm == SURE {
        card = card.child(
            flow(ui).child(ui.t("storageConfirm")).child(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(ui.plain("codex-storage-keep", ui.t("cancel"), idle, forget, owner()))
                    .child(ui.plain(
                        "codex-storage-sure",
                        ui.t("storageClear"),
                        idle,
                        |hero, window, cx| hero.read_storage(true, window, cx),
                        owner(),
                    )),
            ),
        );
    }
    if s.storage_failed {
        card = card.child(super::usage_card::alert(ui, ui.t("storageFailed")));
    }
    card.into_any_element()
}

impl State {
    pub(super) fn tab(&self) -> &'static str {
        if self.tab.is_empty() { "start" } else { self.tab }
    }
    pub(super) fn go(&mut self, tab: &'static str) {
        self.tab = tab;
        self.expanded.clear();
        self.confirm.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_model_is_hidden_once_and_shown_again() {
        let hidden = super::with_model(&[], "a", false);
        assert_eq!(super::with_model(&hidden, "a", false), ["a"]);
        assert_eq!(super::with_model(&hidden, "b", false), ["a", "b"]);
        assert!(super::with_model(&hidden, "a", true).is_empty());
    }

    #[test]
    fn emails_are_masked_like_the_original() {
        assert_eq!(mask("alice@example.com"), "a•••e@example.com");
        assert_eq!(mask("al@example.com"), "a••@example.com");
        assert_eq!(mask("no-address"), "••••");
    }

    #[test]
    fn the_catalog_heading_says_which_list_is_used() {
        let at = |source: &str, refresh: &str, timeout: bool| {
            json!({"catalogStatus":{"source":source,"refresh":refresh,"timeout":timeout}})
        };
        let key = |value: Value| catalog_state(&value, false, false);
        assert_eq!(key(Value::Null), ("catalogSignedOut", false));
        assert_eq!(key(at("online", "ok", false)), ("catalogOnline", false));
        assert_eq!(key(at("cached", "failed", false)), ("catalogCachedFailed", true));
        assert_eq!(key(at("cached", "failed", true)), ("catalogCachedTimeout", true));
        assert_eq!(key(at("unavailable", "failed", true)), ("catalogTimeout", true));
        assert_eq!(key(at("unavailable", "failed", false)), ("catalogFailed", true));
        assert_eq!(key(at("cached", "idle", false)), ("catalogCached", false));
        assert_eq!(catalog_state(&at("cached", "failed", false), true, true).0, "catalogLoading");
    }

    #[test]
    fn the_first_page_opens_until_another_is_chosen() {
        let mut state = State::default();
        assert_eq!(state.tab(), "start");
        state.expanded = "contextMode".into();
        state.go("models");
        assert_eq!(state.tab(), "models");
        assert!(state.expanded.is_empty());
    }
}
