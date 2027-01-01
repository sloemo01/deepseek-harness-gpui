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
/// Older figures are read again when somebody looks at them.
const CURRENT_FOR: i64 = 300;
/// A chat that opens, or DSH itself, is not slowed down by a reading.
const SETTLED: Duration = Duration::from_secs(2);
/// In place of a figure that is not known.
const NO_FIGURE: &str = "–";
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

/// Figures beside the model that are older than this are read again by themselves.
const OLD_AFTER: i64 = 30 * 60;
/// The least time between two readings nobody asked for.
const TRY_AGAIN: i64 = 60;

/// How far a reading may go.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Look {
    /// What the Host knows. Starts nothing.
    Kept,
    /// Asks Claude Code if the Host's figures are old or a limit has started again.
    Due,
    Now,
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

    /// What is left, until the limit starts again.
    fn figure(&self, now: i64) -> Option<f64> {
        self.live(now).then_some(self.left)
    }

    fn rank(&self) -> (u8, bool) {
        let kind = match self.kind { "session" => 0, "week" => 1, _ => 2 };
        (kind, self.model.is_some())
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
    asking: Option<Look>,
    /// Seconds since 1970 of the last question to Claude Code.
    tried: i64,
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

    fn refreshing(&self) -> bool {
        self.asking >= Some(Look::Due)
    }

    fn start(&mut self, look: Look) -> Option<usize> {
        if self.asking >= Some(look) {
            return None;
        }
        self.round += 1;
        self.asking = Some(look);
        if look >= Look::Due {
            self.tried = now();
        }
        self.wanted = false;
        Some(self.round)
    }

    fn answered(&mut self, round: usize, answer: Option<&Value>) {
        if round != self.round {
            return;
        }
        self.asking = None;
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
        self.windows.sort_by_key(Window::rank);
        if self.windows.is_empty() {
            self.popup = Popup::default();
        }
    }

    pub(crate) fn cache(&self) -> Option<Value> {
        let at = self.at?;
        let windows: Vec<_> = self.windows.iter().map(|window| {
            let reset = window.resets.and_then(|(at, _)| jiff::Timestamp::from_second(at).ok());
            json!({"kind": window.kind, "model": window.model, "used": 100.0 - window.left,
                "resetsAt": reset.map(|at| at.to_string()), "observedAt": window.observed_at})
        }).collect();
        (!windows.is_empty()).then(|| json!({"at":at,"windows":windows}))
    }

    pub(crate) fn restore(&mut self, cache: Option<&Value>) {
        if let Some(cache) = cache {
            self.answered(self.round, Some(&json!({ "usage": cache })));
        }
    }

    /// Whether a limit has started again since it was read.
    fn ran_out(&self, now: i64) -> bool {
        self.windows.iter().any(|window| !window.live(now))
    }

    /// Whether the chip lacks a figure, or shows an old one, and Claude Code has
    /// not just been asked.
    fn lacking(&self, now: i64) -> bool {
        let old = self.at.is_none_or(|at| now - at >= OLD_AFTER) || self.ran_out(now);
        old && !self.absent && now - self.tried >= TRY_AGAIN
    }

    fn due(&self, now: i64) -> bool {
        self.at.is_none_or(|at| now - at >= CURRENT_FOR) || self.ran_out(now)
    }

    fn for_chip(&self, model: &str, label: &str) -> Vec<&Window> {
        self.windows.iter().filter(|window| window.for_model(model, label)).collect()
    }

    pub(crate) fn chip(&self, mode: DisplayMode, model: &str, label: &str, room: f32,
        owner: &WeakEntity<Hero>, cx: &App,
    ) -> Option<(f32, AnyElement)> {
        if mode == DisplayMode::Off {
            return None;
        }
        let now = now();
        let rows: Vec<_> = self.for_chip(model, label).into_iter().map(|window| ChipWindow {
            key: format!("claude-quota-{}-{}", window.kind, window.model.as_ref().map_or("all", |name| name.as_ref())),
            seconds: if window.kind == "session" { 5 * HOUR } else { 7 * 24 * HOUR },
            short: window.model.clone().or_else(|| (window.kind == "spend").then(|| local_copy(SPEND, cx))),
            left: window.figure(now),
            warning: window.figure(now).is_some_and(|left| left < LOW),
        }).collect();
        let details = (self.popup.open && !rows.is_empty()).then(|| {
            let body = div().flex().flex_col().gap(px(6.))
                .children(self.updated(cx))
                .children(self.windows.iter().map(|window| tile(window, now, cx)))
                .when(self.failed, |body| body.child(words(local_copy(UNREAD, cx), cx)));
            ChipSource::Claude.card(local_copy(TITLE, cx), super::NAME, self.refreshing(), body, owner, cx)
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
    /// Somebody looks at the limits.
    pub(crate) fn look_at_claude_usage(&mut self, window: &GpuiWindow, cx: &mut Context<Self>) {
        let due = self.settings.claude_code.usage.due(now());
        self.read_claude_usage(if due { Look::Due } else { Look::Kept }, window, cx);
    }

    /// The limits stand beside the model, and nobody has asked for them.
    pub(crate) fn follow_claude_usage(&mut self, window: &GpuiWindow, cx: &mut Context<Self>) {
        let gap = self.claude_usage_mode != DisplayMode::Off && self.settings.claude_code.usage.lacking(now());
        self.read_claude_usage(if gap { Look::Due } else { Look::Kept }, window, cx);
    }

    pub(crate) fn uses_claude_plan(&self) -> bool {
        self.chosen_model().is_some_and(|(provider, _)| provider == crate::app::claude_context::PROVIDER)
    }

    pub(crate) fn read_claude_usage(&mut self, look: Look, window: &GpuiWindow, cx: &mut Context<Self>) {
        let Some(round) = self.settings.claude_code.usage.start(look) else { return };
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let answer = ask(json!({ "do": "usage", "fresh": look == Look::Now, "cachedOnly": look == Look::Kept })).await;
            let _ = this.update_in(cx, |hero, window, cx| {
                let usage = &mut hero.settings.claude_code.usage;
                if usage.round != round {
                    return;
                }
                if look == Look::Kept && answer.is_none() {
                    usage.asking = None;
                } else {
                    usage.answered(round, answer.as_ref());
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
        let now = now();
        let ends = self.settings.claude_code.usage.windows.iter().filter_map(Window::expiry);
        let Some(next) = ends.filter(|at| *at > now).min() else { return };
        self.wake_claude_usage(Duration::from_secs((next - now) as u64), window, cx);
    }

    /// Read what is missing once the page has settled.
    pub(crate) fn settle_claude_usage(&mut self, window: &GpuiWindow, cx: &mut Context<Self>) {
        if self.settings.claude_code.usage.lacking(now()) {
            self.wake_claude_usage(SETTLED, window, cx);
        } else {
            self.schedule_claude_usage_expiry(window, cx);
        }
    }

    fn wake_claude_usage(&mut self, delay: Duration, window: &GpuiWindow, cx: &mut Context<Self>) {
        self.claude_usage_expiry = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let _ = this.update_in(cx, |hero, window, cx| {
                hero.schedule_claude_usage_expiry(window, cx);
                if hero.uses_claude_plan() {
                    hero.follow_claude_usage(window, cx);
                }
                hero.sync_composer(window, cx);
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
        let refresh = cx.listener(|hero, _: &ClickEvent, window, cx| hero.read_claude_usage(Look::Now, window, cx));
        let label = t(cx, if usage.refreshing() { "refreshing" } else { "refresh" });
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
                    (!usage.refreshing()).then_some(refresh),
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
        let card = card.when(usage.failed && usage.asking.is_none(), |card| {
            let error = words(local_copy(UNREAD, cx), cx);
            card.child(error.text_color(p.alias_state_error_primary))
        });
        if usage.at.is_none() {
            return Some(card.child(words(if usage.asking.is_some() { t(cx, "usageLoading").into() }
                else { local_copy(NOT_READ, cx) }, cx)));
        }
        if usage.windows.is_empty() {
            return Some(card.child(words(local_copy(NO_LIMITS, cx), cx)));
        }
        let now = now();
        let tiles = usage.windows.iter()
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
    let figure = window.figure(now);
    let left = figure.map_or(NO_FIGURE.to_owned(), |left| {
        local_copy(LEFT, cx).replace("{value}", &figures::percent(left.round(), language(cx)))
    });
    let ink = if figure.is_some_and(|left| left <= LOW) {
        p.alias_state_error_primary
    } else {
        p.alias_brand_primary_new_colorprimary_new_color
    };
    let even = window.even(now).filter(|_| figure.is_some()).map(|even| {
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
            // The line stays, so that the card keeps its height while the next figure is read.
            .child(if figure.is_some() { resets_at(&json!(at), "resets", cx) } else { "\u{a0}".to_owned() })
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
                .child(meter(figure.unwrap_or_default(), ink, cx))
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
        let cached = usage.start(Look::Kept).unwrap();
        assert!(!usage.refreshing());
        let fresh = usage.start(Look::Now).unwrap();
        assert!(fresh > cached);
        assert!([Look::Kept, Look::Due, Look::Now].into_iter().all(|look| usage.start(look).is_none()));
        usage.answered(cached, Some(&json!({"usage": {"at": 1}})));
        assert!(usage.refreshing() && usage.at.is_none());
        usage.answered(fresh, Some(&json!({"usage": {"at": 2}})));
        assert_eq!(usage.asking, None);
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
            {"kind":"week", "used":20.0, "model":"Sonnet"},
            {"kind":"week", "used":30.0},
        ] }));
        let parts = |model, label| state.for_chip(model, label).into_iter().map(|w| w.left).collect::<Vec<_>>();
        assert_eq!(parts("claude-opus-4-6", "Claude Opus 4.6"), [58., 70., 91.]);
        assert_eq!(parts("claude-sonnet-5", "Sonnet"), [58., 70., 80.]);
        let mut loaded = Usage::default();
        loaded.restore(Some(&state.cache().unwrap()));
        assert_eq!(loaded.windows, state.windows);
        assert!(read(json!({"at": 1, "windows": null})).for_chip("opus", "Opus").is_empty());
    }

    #[test]
    fn a_limit_that_has_started_again_keeps_its_place_and_asks_for_its_figure() {
        let state = read(json!({"at": 6 * HOUR, "windows": [
            {"kind": "session", "used": 42.0, "observedAt": 2 * HOUR},
            {"kind": "week", "used": 9.0},
            {"kind": "spend", "used": 25.0},
        ]}));
        let cache = state.cache().unwrap();
        assert!(cache["windows"][0]["resetsAt"].is_null());
        let mut reopened = Usage::default();
        reopened.restore(Some(&cache));
        let figures = |at| reopened.for_chip("opus", "Opus").into_iter().map(|w| (w.kind, w.figure(at))).collect::<Vec<_>>();
        let early = 6 * HOUR + CURRENT_FOR - 1;
        assert_eq!(figures(early), [("session", Some(58.)), ("week", Some(91.)), ("spend", Some(75.))]);
        assert!(!reopened.ran_out(early) && !reopened.due(early));
        assert!(!reopened.ran_out(early + 1) && reopened.due(early + 1), "an old reading is only due for somebody who looks");
        assert_eq!(figures(7 * HOUR), [("session", None), ("week", Some(91.)), ("spend", Some(75.))]);
        assert!(reopened.ran_out(7 * HOUR));
        let later = 6 * HOUR + 7 * 24 * HOUR;
        assert_eq!(figures(later), [("session", None), ("week", None), ("spend", Some(75.))]);
        // The next reading has no five hours: only then the row goes.
        reopened.answered(0, Some(&json!({"usage": {"at": later, "windows": [{"kind": "week", "used": 1.0}]}})));
        assert_eq!(reopened.windows.iter().map(|w| w.kind).collect::<Vec<_>>(), ["week"]);
        assert!(!reopened.due(later));
    }

    #[test]
    fn missing_and_old_figures_are_read_without_a_refresh_but_not_again_and_again() {
        let mut usage = Usage::default();
        assert!(usage.lacking(now()), "nothing was read yet");
        assert_eq!(usage.start(Look::Kept), Some(1));
        assert!(usage.lacking(now()), "what the Host has kept is no question to Claude Code");
        assert_eq!(usage.start(Look::Due), Some(2));
        usage.answered(2, None);
        assert!(!usage.lacking(now()) && usage.lacking(now() + TRY_AGAIN));
        let at = now();
        usage.answered(2, Some(&json!({"usage": {"at": at, "windows": [{"kind": "week", "used": 9.0}]}})));
        assert!(!usage.lacking(at + OLD_AFTER - 1) && usage.lacking(at + OLD_AFTER));
        usage.absent = true;
        assert!(!usage.lacking(at + OLD_AFTER));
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
