//! The card with the used part of the Claude plan. Claude Code tells it to the
//! Host, without a request to a model.

use std::{rc::Rc, time::Duration};

use dsh_client_ui_primitives::units::u131b::controls::{SegmentedTab, segmented_control};
use dsh_ui_prelude::{ActiveTheme, Locale};
use gpui::{
    AnyElement, App, ClickEvent, Context, Div, FontWeight, ParentElement, SharedString, Styled,
    WeakEntity, Window as GpuiWindow, div,
    prelude::*, px,
};
use serde_json::{Value, json};

use super::{Copy, Hero, ask, title, words};
use crate::app::{
    codex::{
        figures, frame, language, plain_button,
        quota::{ChipSource, ChipWindow, Popup, meter, normal, now, resets_at},
        t,
    },
    session_menu::local_copy,
};

const HOUR: i64 = 3_600;
/// From this part on a bar is red, as on the page for Codex.
const LOW: f64 = 20.;

const TITLE: Copy = &[
    (Locale::En, "Plan usage"),
    (Locale::Zh, "套餐用量"),
    (Locale::Ja, "プランの使用量"),
    (Locale::Es, "Uso del plan"),
    (Locale::Fr, "Utilisation du forfait"),
    (Locale::De, "Verbrauch deines Abos"),
    (Locale::Ru, "Использование тарифа"),
    (Locale::Pt, "Uso do plano"),
];
const SESSION: Copy = &[
    (Locale::En, "5-hour session"),
    (Locale::Zh, "5 小时会话"),
    (Locale::Ja, "5時間のセッション"),
    (Locale::Es, "Sesión de 5 horas"),
    (Locale::Fr, "Session de 5 heures"),
    (Locale::De, "5-Stunden-Sitzung"),
    (Locale::Ru, "5-часовой сеанс"),
    (Locale::Pt, "Sessão de 5 horas"),
];
const WEEK: Copy = &[
    (Locale::En, "Week"),
    (Locale::Zh, "每周"),
    (Locale::Ja, "週間"),
    (Locale::Es, "Semana"),
    (Locale::Fr, "Semaine"),
    (Locale::De, "Woche"),
    (Locale::Ru, "Неделя"),
    (Locale::Pt, "Semana"),
];
const SPEND: Copy = &[
    (Locale::En, "Monthly spend"),
    (Locale::Zh, "每月支出"),
    (Locale::Ja, "月間の支出"),
    (Locale::Es, "Gasto mensual"),
    (Locale::Fr, "Dépenses du mois"),
    (Locale::De, "Ausgaben im Monat"),
    (Locale::Ru, "Расходы за месяц"),
    (Locale::Pt, "Gasto mensal"),
];
const LEFT: Copy = &[
    (Locale::En, "{value}% left"),
    (Locale::Zh, "剩余 {value}%"),
    (Locale::Ja, "残り {value}%"),
    (Locale::Es, "queda {value} %"),
    (Locale::Fr, "reste {value} %"),
    (Locale::De, "noch {value} %"),
    (Locale::Ru, "осталось {value} %"),
    (Locale::Pt, "restam {value}%"),
];
const PACE: Copy = &[
    (
        Locale::En,
        "The line in a bar shows what even use would leave.",
    ),
    (Locale::Zh, "条形中的竖线表示按均匀用量应剩余的部分"),
    (Locale::Ja, "バーの線は、均等に使った場合の残りを示します。"),
    (
        Locale::Es,
        "La línea de cada barra muestra lo que quedaría con un uso uniforme.",
    ),
    (
        Locale::Fr,
        "Le trait dans une barre montre ce qu'il resterait avec un usage régulier.",
    ),
    (
        Locale::De,
        "Der Strich im Balken zeigt, was bei gleichmäßigem Verbrauch übrig wäre.",
    ),
    (
        Locale::Ru,
        "Черта на шкале показывает, сколько осталось бы при равномерном расходе.",
    ),
    (
        Locale::Pt,
        "A linha na barra mostra quanto restaria com um uso uniforme.",
    ),
];
const NO_LIMITS: Copy = &[
    (
        Locale::En,
        "Claude Code reports no plan limits for this account.",
    ),
    (Locale::Zh, "Claude Code 未报告此账户的套餐限额"),
    (
        Locale::Ja,
        "Claude Code はこのアカウントのプラン上限を報告していません。",
    ),
    (
        Locale::Es,
        "Claude Code no indica límites del plan para esta cuenta.",
    ),
    (
        Locale::Fr,
        "Claude Code n'indique aucune limite de forfait pour ce compte.",
    ),
    (
        Locale::De,
        "Claude Code meldet für dieses Konto keine Abo-Limits.",
    ),
    (
        Locale::Ru,
        "Claude Code не сообщает о лимитах тарифа для этого аккаунта.",
    ),
    (
        Locale::Pt,
        "O Claude Code não informa limites do plano para esta conta.",
    ),
];
const UNREAD: Copy = &[
    (Locale::En, "The usage could not be read. Try again."),
    (Locale::Zh, "无法读取用量，请重试"),
    (
        Locale::Ja,
        "使用量を読み取れませんでした。もう一度お試しください。",
    ),
    (Locale::Es, "No se pudo leer el uso. Inténtalo de nuevo."),
    (Locale::Fr, "L'utilisation n'a pas pu être lue. Réessayez."),
    (
        Locale::De,
        "Der Verbrauch konnte nicht gelesen werden. Versuche es noch einmal.",
    ),
    (
        Locale::Ru,
        "Не удалось получить данные об использовании. Попробуйте ещё раз.",
    ),
    (Locale::Pt, "Não foi possível ler o uso. Tente novamente."),
];
const BESIDE: Copy = &[
    (Locale::En, "Beside the model"),
    (Locale::Zh, "在模型旁显示"),
    (Locale::Ja, "モデル名の横に表示"),
    (Locale::Es, "Junto al modelo"),
    (Locale::Fr, "À côté du modèle"),
    (Locale::De, "Neben dem Modell"),
    (Locale::Ru, "Рядом с моделью"),
    (Locale::Pt, "Ao lado do modelo"),
];
const BARS: Copy = &[
    (Locale::En, "Bars"),
    (Locale::Zh, "条形图"),
    (Locale::Ja, "バー"),
    (Locale::Es, "Barras"),
    (Locale::Fr, "Barres"),
    (Locale::De, "Balken"),
    (Locale::Ru, "Шкалы"),
    (Locale::Pt, "Barras"),
];
const NOT_READ: Copy = &[
    (Locale::En, "Refresh to read your plan limits."),
    (Locale::Zh, "刷新以查看套餐限额。"),
    (Locale::Ja, "更新してプランの上限を確認してください。"),
    (Locale::Es, "Actualiza para consultar los límites del plan."),
    (Locale::Fr, "Actualisez pour consulter les limites du forfait."),
    (Locale::De, "Aktualisiere, um die Limits deines Abos zu sehen."),
    (Locale::Ru, "Обновите данные, чтобы увидеть лимиты тарифа."),
    (Locale::Pt, "Atualize para ver os limites do plano."),
];

#[cfg(test)]
pub(super) const TABLES: [Copy; 11] = [TITLE, SESSION, WEEK, SPEND, LEFT, PACE, NO_LIMITS, UNREAD, BESIDE, BARS, NOT_READ];

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(crate) enum DisplayMode {
    Off,
    #[default]
    Percent,
    Bars,
}

impl DisplayMode {
    pub(crate) fn read(value: &str) -> Self {
        match value { "off" => Self::Off, "bar" => Self::Bars, _ => Self::Percent }
    }

    fn id(self) -> &'static str {
        match self { Self::Off => "off", Self::Percent => "percent", Self::Bars => "bar" }
    }

    pub(crate) fn stored() -> Self {
        let value = crate::app::shared_preferences::get(crate::app::shared_preferences::CLAUDE_USAGE);
        Self::read(value.as_deref().unwrap_or_default())
    }
}

/// One limit of the plan.
#[derive(Debug, Clone, PartialEq)]
struct Window {
    kind: &'static str,
    name: Copy,
    /// The model it counts for, if not for all.
    model: Option<SharedString>,
    /// The part that is left in percent.
    left: f64,
    /// Seconds since 1970, and how long the window is.
    resets: Option<(i64, i64)>,
    observed_at: i64,
    length: i64,
}

impl Window {
    fn read(value: &Value, reading_at: i64) -> Option<Self> {
        let (kind, name, length) = match value["kind"].as_str()? {
            "session" => ("session", SESSION, 5 * HOUR),
            "week" => ("week", WEEK, 7 * 24 * HOUR),
            "spend" => ("spend", SPEND, 0),
            _ => return None,
        };
        let resets = value["resetsAt"].as_str();
        let resets = resets.and_then(|at| at.parse::<jiff::Timestamp>().ok());
        Some(Self {
            kind,
            name,
            model: value["model"].as_str().map(|name| name.to_owned().into()),
            left: 100. - value["used"].as_f64()?.clamp(0., 100.),
            resets: resets.map(|at| (at.as_second(), length)),
            observed_at: value["observedAt"].as_i64().unwrap_or(reading_at),
            length,
        })
    }

    /// The part in percent that even use would have left at `now`.
    fn even(&self, now: i64) -> Option<f64> {
        let (at, length) = self.resets.filter(|(_, length)| *length > 0)?;
        Some(((at - now) as f64 / length as f64 * 100.).clamp(0., 100.))
    }

    fn live(&self, now: i64) -> bool {
        self.expiry().is_none_or(|at| at > now)
    }

    /// A quota without a reported reset is not current for longer than its window.
    fn expiry(&self) -> Option<i64> {
        self.resets.map(|(at, _)| at).or_else(|| {
            (self.length > 0).then(|| self.observed_at.saturating_add(self.length))
        })
    }

    fn for_model(&self, model: &str, label: &str) -> bool {
        self.model.as_ref().is_none_or(|scope| {
            let scope = normal(scope);
            let scope = scope.strip_prefix("claude-").unwrap_or(&scope);
            !scope.is_empty() && [model, label].into_iter().any(|name| {
                format!("-{}-", normal(name)).contains(&format!("-{scope}-"))
            })
        })
    }
}

#[derive(Clone, Default)]
pub(crate) struct Usage {
    /// Seconds since 1970 of the last reading. `None` before the first one.
    at: Option<i64>,
    /// Empty for an account without limits.
    windows: Vec<Window>,
    failed: bool,
    /// This DSH runs no Claude chats, so it cannot ask.
    absent: bool,
    busy: bool,
    fresh_in_flight: bool,
    /// Counts the requests; only the answer to the latest one counts.
    round: usize,
    /// Read it as soon as somebody is known to be signed in.
    pub(super) wanted: bool,
    pub(crate) popup: Popup,
}

impl Usage {
    /// Another account is signed in, or none.
    pub(super) fn forget(&mut self) {
        *self = Self {
            round: self.round + 1,
            wanted: true,
            ..Self::default()
        };
    }

    pub(super) fn round(&self) -> usize { self.round }

    fn start(&mut self, fresh: bool) -> Option<usize> {
        if self.busy && (!fresh || self.fresh_in_flight) {
            return None;
        }
        self.round += 1;
        self.busy = true;
        self.fresh_in_flight = fresh;
        self.wanted = false;
        Some(self.round)
    }

    fn answered(&mut self, round: usize, answer: Option<&Value>) {
        if round != self.round {
            return;
        }
        self.busy = false;
        self.fresh_in_flight = false;
        let Some(usage) = answer.map(|answer| &answer["usage"]) else {
            self.failed = true;
            return;
        };
        self.absent = usage.is_null();
        self.failed = usage["failed"] == true;
        if !self.absent && usage["at"].is_null() && usage["cleared"] != true {
            return;
        }
        self.at = usage["at"].as_i64();
        let reading_at = self.at.unwrap_or_default();
        let windows = usage["windows"].as_array().into_iter().flatten();
        self.windows = windows.filter_map(|window| Window::read(window, reading_at)).collect();
        if self.windows.is_empty() {
            self.popup = Popup::default();
        }
    }

    pub(crate) fn cache(&self, now: i64) -> Option<Value> {
        let at = self.at?;
        let windows: Vec<_> = self.windows.iter().filter(|window| window.live(now)).map(|window| {
            let reset = window.resets.and_then(|(at, _)| jiff::Timestamp::from_second(at).ok());
            json!({"kind": window.kind, "model": window.model, "used": 100.0 - window.left,
                "resetsAt": reset.map(|at| at.to_string()), "observedAt": window.observed_at})
        }).collect();
        (!windows.is_empty()).then(|| json!({"at":at,"windows":windows}))
    }

    pub(crate) fn restore(&mut self, cache: Option<&Value>, now: i64) {
        if let Some(cache) = cache {
            self.answered(self.round, Some(&json!({ "usage": cache })));
            self.expire(now);
        }
    }

    fn expire(&mut self, now: i64) {
        let had_limits = !self.windows.is_empty();
        self.windows.retain(|window| window.live(now));
        if had_limits && self.windows.is_empty() {
            self.at = None;
            self.popup = Popup::default();
        }
    }

    fn for_chip(&self, model: &str, label: &str, now: i64) -> Vec<&Window> {
        let rank = |window: &Window| match window.kind { "session" => 0, "week" => 1, _ => 2 };
        let mut rows: Vec<_> = self.windows.iter()
            .filter(|window| window.live(now) && window.for_model(model, label)).collect();
        rows.sort_by_key(|window| (rank(window), window.model.is_some()));
        rows
    }

    pub(crate) fn chip(&self, mode: DisplayMode, model: &str, label: &str, room: f32,
        owner: &WeakEntity<Hero>, cx: &App,
    ) -> Option<(f32, AnyElement)> {
        if mode == DisplayMode::Off {
            return None;
        }
        let now = now();
        let rows: Vec<_> = self.for_chip(model, label, now).into_iter().map(|window| ChipWindow {
            key: format!("claude-quota-{}-{}", window.kind, window.model.as_ref().map_or("all", |name| name.as_ref())),
            seconds: if window.kind == "session" { 5 * HOUR } else { 7 * 24 * HOUR },
            short: (window.kind == "spend").then(|| local_copy(SPEND, cx)),
            left: window.left,
            warning: window.left < LOW,
        }).collect();
        let details = (self.popup.open && !rows.is_empty()).then(|| {
            let body = div().flex().flex_col().gap(px(6.))
                .children(self.updated(cx))
                .children(self.windows.iter().filter(|window| window.live(now)).map(|window| tile(window, now, cx)))
                .when(self.failed, |body| body.child(words(local_copy(UNREAD, cx), cx)));
            ChipSource::Claude.card(local_copy(TITLE, cx), super::NAME, self.fresh_in_flight, body, owner, cx)
        });
        ChipSource::Claude.chip(&rows, room, mode == DisplayMode::Bars, details, owner, cx)
    }

    fn updated(&self, cx: &App) -> Option<Div> {
        self.at.and_then(figures::local).map(|at| {
            let key = if self.failed { "usageLastKnown" } else { "usageUpdated" };
            let stamp = figures::stamp(at, language(cx));
            small(t(cx, key).replace("{value}", &stamp).into(), cx)
        })
    }
}

fn small(text: SharedString, cx: &App) -> Div {
    div().text_size(px(11.)).line_height(px(17.))
        .text_color(cx.theme().palette.alias_label_tertiary).child(text)
}

impl Hero {
    pub(crate) fn read_claude_usage(&mut self, fresh: bool, window: &GpuiWindow, cx: &mut Context<Self>) {
        let Some(round) = self.settings.claude_code.usage.start(fresh) else { return };
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let answer = ask(json!({ "do": "usage", "fresh": fresh, "cachedOnly": !fresh })).await;
            let _ = this.update_in(cx, |hero, window, cx| {
                let usage = &mut hero.settings.claude_code.usage;
                if usage.round != round {
                    return;
                }
                if !fresh && answer.is_none() {
                    usage.busy = false;
                } else {
                    usage.answered(round, answer.as_ref());
                    usage.expire(now());
                }
                hero.schedule_claude_usage_expiry(window, cx);
                hero.sync_composer(window, cx);
                hero.save_sidebar_snapshot(cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn schedule_claude_usage_expiry(&mut self, window: &GpuiWindow, cx: &mut Context<Self>) {
        self.claude_usage_expiry = None;
        let next = self.settings.claude_code.usage.windows.iter().filter_map(Window::expiry).min();
        let Some(next) = next else { return };
        let delay = Duration::from_secs(next.saturating_sub(now()).max(1) as u64);
        self.claude_usage_expiry = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let _ = this.update_in(cx, |hero, window, cx| {
                hero.settings.claude_code.usage.expire(now());
                hero.schedule_claude_usage_expiry(window, cx);
                hero.sync_composer(window, cx);
                hero.save_sidebar_snapshot(cx);
                cx.notify();
            });
        }));
    }

    pub(crate) fn invalidate_claude_usage(&mut self, window: &GpuiWindow, cx: &mut Context<Self>) {
        self.settings.claude_code.usage.forget();
        self.claude_usage_expiry = None;
        self.sync_composer(window, cx);
        self.save_sidebar_snapshot(cx);
        cx.notify();
    }

    pub(super) fn claude_usage_card(&self, cx: &mut Context<Self>) -> Option<Div> {
        let state = &self.settings.claude_code;
        let usage = &state.usage;
        if state.signed_in != Some(true) || usage.absent {
            return None;
        }
        let p = cx.theme().palette;
        let updated = usage.updated(cx);
        let refresh = cx.listener(|hero, _: &ClickEvent, window, cx| hero.read_claude_usage(true, window, cx));
        let label = t(cx, if usage.fresh_in_flight { "refreshing" } else { "refresh" });
        let top = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .min_h(px(32.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .child(title(local_copy(TITLE, cx)))
                    .children(updated),
            )
            .child(
                plain_button(
                    "claude-code-usage",
                    label,
                    (!usage.fresh_in_flight).then_some(refresh),
                    cx,
                )
                .flex_none(),
            );
        let choices = [
            (DisplayMode::Off, SharedString::from(t(cx, "quickQuotaOff"))),
            (DisplayMode::Percent, SharedString::from(t(cx, "quickQuotaPercent"))),
            (DisplayMode::Bars, local_copy(BARS, cx)),
        ].into_iter().map(|(mode, text)| {
            let id = mode.id();
            SegmentedTab::text(id, text, format!("claude-usage-mode-{id}"), "claude-usage")
        }).collect();
        let owner = cx.weak_entity();
        let changed = Rc::new(move |id: String, window: &mut GpuiWindow, cx: &mut App| {
            let _ = owner.update(cx, |hero, cx| {
                use crate::app::shared_preferences as prefs;
                let mode = DisplayMode::read(&id);
                prefs::set(prefs::CLAUDE_USAGE, mode.id().to_owned());
                hero.claude_usage_mode = mode;
                hero.settings.claude_code.usage.popup = Popup::default();
                hero.send_shared_preferences(window, cx);
                hero.sync_composer(window, cx);
                cx.notify();
            });
        });
        let card = frame(cx).py(px(10.)).gap(px(8.)).child(top).child(
            div().flex().flex_wrap().items_center().justify_between().gap(px(8.))
                .child(words(local_copy(BESIDE, cx), cx))
                .child(segmented_control("claude-usage-mode", choices, self.claude_usage_mode.id(),
                    false, crate::platform::reduced_motion(), changed)),
        );
        let card = card.when(usage.failed && !usage.busy, |card| {
            let error = words(local_copy(UNREAD, cx), cx);
            card.child(error.text_color(p.alias_state_error_primary))
        });
        if usage.at.is_none() {
            return Some(card.child(words(if usage.busy { t(cx, "usageLoading").into() }
                else { local_copy(NOT_READ, cx) }, cx)));
        }
        if usage.windows.is_empty() {
            return Some(card.child(words(local_copy(NO_LIMITS, cx), cx)));
        }
        let now = now();
        let tiles = usage.windows.iter().filter(|window| window.live(now))
            .map(|window| tile(window, now, cx).flex_grow().flex_basis(px(190.)));
        let paced = usage.windows.iter().any(|w| w.live(now) && w.even(now).is_some());
        Some(
            card.child(div().flex().flex_wrap().gap(px(6.)).children(tiles))
                .when(paced, |card| card.child(small(local_copy(PACE, cx), cx))),
        )
    }
}

/// The name and what is left, the bar, and when it starts again.
fn tile(window: &Window, now: i64, cx: &App) -> Div {
    let p = cx.theme().palette;
    let mut name = local_copy(window.name, cx).to_string();
    if let Some(model) = &window.model {
        name = format!("{name} · {model}");
    }
    let left = figures::percent(window.left.round(), language(cx));
    let left = local_copy(LEFT, cx).replace("{value}", &left);
    let ink = if window.left <= LOW {
        p.alias_state_error_primary
    } else {
        p.alias_brand_primary_new_colorprimary_new_color
    };
    let even = window.even(now).map(|even| {
        div()
            .absolute()
            .top(px(-3.))
            .left(gpui::relative(even as f32 / 100.))
            .ml(px(-1.))
            .w(px(2.))
            .h(px(10.))
            .rounded_full()
            .bg(p.alias_label_primary)
    });
    let resets = window.resets.map(|(at, _)| {
        div()
            .text_size(px(11.))
            .line_height(px(17.))
            .text_color(p.alias_label_tertiary)
            .child(resets_at(&json!(at), "resets", cx))
    });
    let kind = window.kind.to_string();
    div()
        .debug_selector(move || format!("claude-usage-{kind}"))
        .flex()
        .flex_col()
        .min_w_0()
        .gap(px(6.))
        .px(px(12.))
        .py(px(9.))
        .rounded(px(10.))
        .bg(p.alias_bg_module_platform)
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_baseline()
                .justify_between()
                .gap_x(px(10.))
                // Rows align at the bottom of their lines; this height puts both
                // texts on one baseline.
                .child(words(name.into(), cx).line_height(px(20.)))
                .child(
                    div()
                        .text_size(px(14.))
                        .line_height(px(22.))
                        .font_weight(FontWeight::MEDIUM)
                        .child(left),
                ),
        )
        .child(
            div()
                .relative()
                .my(px(3.))
                .child(meter(window.left, ink, cx))
                .children(even),
        )
        .children(resets)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(usage: Value) -> Usage {
        let mut state = Usage::default();
        state.answered(0, Some(&json!({ "usage": usage })));
        state
    }

    #[test]
    fn a_manual_refresh_takes_priority_over_a_silent_cache_read() {
        let mut usage = Usage::default();
        let cached = usage.start(false).unwrap();
        let fresh = usage.start(true).unwrap();
        assert!(fresh > cached);
        assert!(usage.start(false).is_none() && usage.start(true).is_none());
        usage.answered(cached, Some(&json!({"usage": {"at": 1}})));
        assert!(usage.fresh_in_flight && usage.at.is_none());
        usage.answered(fresh, Some(&json!({"usage": {"at": 2}})));
        assert!(!usage.fresh_in_flight && !usage.busy);
        assert_eq!(usage.at, Some(2));
    }

    #[test]
    fn a_bar_shows_what_is_left_and_what_even_use_would_leave() {
        let state = read(json!({ "at": 1, "failed": false, "windows": [
            { "kind": "session", "model": null, "used": 42.0, "resetsAt": "2026-12-28T03:00:00Z" },
            { "kind": "week", "model": "Fable", "used": 100.0, "resetsAt": null },
            { "kind": "spend", "model": null, "used": 25.0, "resetsAt": null },
            { "kind": "not known yet", "used": 1.0 },
        ] }));
        let [session, week, spend] = &state.windows[..] else {
            panic!("{:?}", state.windows)
        };
        assert_eq!((session.left, week.left, spend.left), (58., 0., 75.));
        assert_eq!(week.model, Some("Fable".into()));
        let (end, length) = session.resets.unwrap();
        assert_eq!(length, 5 * HOUR);
        assert_eq!(session.even(end - HOUR), Some(20.));
        assert_eq!(session.even(end - 6 * HOUR), Some(100.));
        assert_eq!(session.even(end + 1), Some(0.));
        assert_eq!((week.even(end), spend.even(end)), (None, None));
    }

    #[test]
    fn an_older_account_leaves_nothing_behind() {
        let mut state = read(json!({ "at": 1, "failed": false, "windows": [
            { "kind": "session", "used": 1.0 },
        ] }));
        let round = state.round;
        state.forget();
        assert!(state.at.is_none() && state.windows.is_empty() && state.wanted);
        // Its answer was still on the way.
        state.answered(round, Some(&json!({ "usage": { "at": 2 } })));
        assert_eq!(state.at, None);
    }

    #[test]
    fn a_lost_answer_leaves_the_last_reading() {
        let mut state = read(json!({ "at": 1, "failed": false, "windows": [
            { "kind": "session", "used": 1.0 },
        ] }));
        state.answered(0, None);
        assert_eq!(
            (state.at, state.windows.len(), state.failed),
            (Some(1), 1, true)
        );
        assert!(read(Value::Null).absent);
    }

    #[test]
    fn the_first_cache_only_read_keeps_figures_until_the_host_knows_the_account_changed() {
        let mut state = read(json!({ "at": 1, "windows": [{ "kind": "session", "used": 42.0 }] }));
        state.answered(0, Some(&json!({ "usage": { "at": null, "windows": null, "failed": false } })));
        assert_eq!(state.windows.first().map(|window| window.left), Some(58.0));
        state.answered(0, Some(&json!({ "usage": { "at": null, "windows": null, "cleared": true } })));
        assert!(state.windows.is_empty());
    }

    #[test]
    fn cache_and_chip_keep_the_five_hour_limit_and_only_the_models_own_week() {
        let state = read(json!({ "at": 1, "windows": [
            {"kind":"week", "used":9.0, "model":"Claude Opus"},
            {"kind":"session", "used":42.0},
            {"kind":"week", "used":20.0, "model":"Sonnet", "resetsAt":"1970-01-01T00:00:10Z"},
            {"kind":"week", "used":30.0},
        ] }));
        let parts = |model, label| state.for_chip(model, label, 11).into_iter().map(|w| w.left).collect::<Vec<_>>();
        assert_eq!(parts("claude-opus-4-6", "Claude Opus 4.6"), [58., 70., 91.]);
        assert_eq!(parts("claude-sonnet-5", "Sonnet"), [58., 70.]);
        let cache = state.cache(11).unwrap();
        assert_eq!(cache["windows"].as_array().unwrap().len(), 3);
        let mut loaded = Usage::default();
        loaded.restore(Some(&cache), 11);
        assert_eq!(loaded.windows.len(), 3);
        assert!(read(json!({"at": 1, "windows": null})).for_chip("opus", "Opus", 11).is_empty());
    }

    #[test]
    fn limits_without_a_reported_reset_expire_independently_after_restore() {
        let state = read(json!({"at": 6 * HOUR, "windows": [
            {"kind": "session", "used": 42.0, "observedAt": 2 * HOUR},
            {"kind": "week", "used": 9.0},
            {"kind": "spend", "used": 25.0},
        ]}));
        let cache = state.cache(6 * HOUR).unwrap();
        assert!(cache["windows"][0]["resetsAt"].is_null());
        let mut reopened = Usage::default();
        reopened.restore(Some(&cache), 7 * HOUR);
        assert_eq!(reopened.windows.iter().map(|w| w.kind).collect::<Vec<_>>(), ["week", "spend"]);
        reopened.expire(6 * HOUR + 7 * 24 * HOUR);
        assert_eq!(reopened.windows.iter().map(|w| w.kind).collect::<Vec<_>>(), ["spend"]);
    }

    struct OpenDetails {
        hero: gpui::Entity<Hero>,
        state: Usage,
    }

    impl gpui::Render for OpenDetails {
        fn render(&mut self, _: &mut GpuiWindow, cx: &mut Context<Self>) -> impl IntoElement {
            let owner = self.hero.downgrade();
            div().size_full().flex().items_end().children(
                self.state.chip(DisplayMode::Percent, "opus", "Opus", 250., &owner, cx).map(|(_, chip)| chip),
            )
        }
    }

    #[gpui::test]
    fn a_window_in_the_details_is_as_tall_as_what_it_says(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let resets = |hours: i64| jiff::Timestamp::from_second(now() + hours * HOUR).unwrap().to_string();
        let mut state = read(json!({ "at": now(), "windows": [
            {"kind": "session", "used": 2.0, "resetsAt": resets(1)},
            {"kind": "week", "used": 55.0, "resetsAt": resets(24)},
        ] }));
        state.popup.open = true;
        let (_, cx) = cx.add_window_view(|window, cx| OpenDetails { hero: cx.new(|cx| Hero::new(window, cx)), state });
        cx.run_until_parked();
        let session = cx.debug_bounds("claude-usage-session").expect("the five hours");
        let week = cx.debug_bounds("claude-usage-week").expect("the week");
        for card in [session, week] {
            assert!(card.size.height > px(60.) && card.size.height < px(100.), "{card:?}");
        }
        assert_eq!(week.top() - session.bottom(), px(6.));
    }

    #[gpui::test]
    fn the_week_gives_way_and_display_mode_survives_account_changes(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (hero, cx) = cx.add_window_view(Hero::new);
        hero.update_in(cx, |hero, window, cx| {
            let state = read(json!({ "at": now(), "windows": [
                {"kind": "week", "used": 9.0}, {"kind": "session", "used": 42.0},
            ] }));
            let width = |room| state.chip(DisplayMode::Percent, "opus", "Opus", room, &cx.weak_entity(), cx).unwrap().0;
            assert!(width(250.0) > width(1.0));
            hero.settings.claude_code.usage = state;
            hero.claude_usage_mode = DisplayMode::Bars;
            hero.invalidate_claude_usage(window, cx);
            assert_eq!(hero.claude_usage_mode, DisplayMode::Bars);
            assert!(hero.settings.claude_code.usage.windows.is_empty());
        });
    }
}
