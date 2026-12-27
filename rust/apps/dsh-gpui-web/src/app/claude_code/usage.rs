//! The card with the used part of the Claude plan. Claude Code tells it to the
//! Host, without a request to a model.

use dsh_ui_prelude::{ActiveTheme, Locale};
use gpui::{
    App, ClickEvent, Context, Div, FontWeight, ParentElement, SharedString, Styled, div,
    prelude::*, px,
};
use serde_json::{Value, json};

use super::{Copy, Hero, ask, title, words};
use crate::app::{
    codex::{
        figures, frame, language, plain_button,
        quota::{meter, now, resets_at},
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

#[cfg(test)]
pub(super) const TABLES: [Copy; 8] = [TITLE, SESSION, WEEK, SPEND, LEFT, PACE, NO_LIMITS, UNREAD];

/// One limit of the plan.
#[derive(Debug, Clone, PartialEq)]
struct Window {
    name: Copy,
    /// The model it counts for, if not for all.
    model: Option<SharedString>,
    /// The part that is left in percent.
    left: f64,
    /// Seconds since 1970, and how long the window is.
    resets: Option<(i64, i64)>,
}

impl Window {
    fn read(value: &Value) -> Option<Self> {
        let (name, length) = match value["kind"].as_str()? {
            "session" => (SESSION, 5 * HOUR),
            "week" => (WEEK, 7 * 24 * HOUR),
            "spend" => (SPEND, 0),
            _ => return None,
        };
        let resets = value["resetsAt"].as_str();
        let resets = resets.and_then(|at| at.parse::<jiff::Timestamp>().ok());
        Some(Self {
            name,
            model: value["model"].as_str().map(|name| name.to_owned().into()),
            left: 100. - value["used"].as_f64()?.clamp(0., 100.),
            resets: resets.map(|at| (at.as_second(), length)),
        })
    }

    /// The part in percent that even use would have left at `now`.
    fn even(&self, now: i64) -> Option<f64> {
        let (at, length) = self.resets.filter(|(_, length)| *length > 0)?;
        Some(((at - now) as f64 / length as f64 * 100.).clamp(0., 100.))
    }
}

#[derive(Default)]
pub(super) struct Usage {
    /// Seconds since 1970 of the last reading. `None` before the first one.
    at: Option<i64>,
    /// Empty for an account without limits.
    windows: Vec<Window>,
    failed: bool,
    /// This DSH runs no Claude chats, so it cannot ask.
    absent: bool,
    busy: bool,
    /// Counts the requests; only the answer to the latest one counts.
    round: usize,
    /// Read it as soon as somebody is known to be signed in.
    pub(super) wanted: bool,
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

    fn answered(&mut self, round: usize, answer: Option<&Value>) {
        if round != self.round {
            return;
        }
        self.busy = false;
        let Some(usage) = answer.map(|answer| &answer["usage"]) else {
            self.failed = true;
            return;
        };
        self.absent = usage.is_null();
        self.failed = usage["failed"] == true;
        self.at = usage["at"].as_i64();
        let windows = usage["windows"].as_array().into_iter().flatten();
        self.windows = windows.filter_map(Window::read).collect();
    }
}

impl Hero {
    pub(super) fn read_claude_usage(&mut self, fresh: bool, cx: &mut Context<Self>) {
        let usage = &mut self.settings.claude_code.usage;
        usage.round += 1;
        usage.busy = true;
        usage.wanted = false;
        let round = usage.round;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let answer = ask(json!({ "do": "usage", "fresh": fresh })).await;
            let _ = this.update(cx, |hero, cx| {
                let usage = &mut hero.settings.claude_code.usage;
                usage.answered(round, answer.as_ref());
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn claude_usage_card(&self, cx: &mut Context<Self>) -> Option<Div> {
        let state = &self.settings.claude_code;
        let usage = &state.usage;
        if state.signed_in != Some(true) || usage.absent {
            return None;
        }
        let p = cx.theme().palette;
        let small = |text: SharedString| {
            div()
                .text_size(px(11.))
                .line_height(px(17.))
                .text_color(p.alias_label_tertiary)
                .child(text)
        };
        let updated = usage.at.and_then(figures::local).map(|at| {
            let key = if usage.failed {
                "usageLastKnown"
            } else {
                "usageUpdated"
            };
            let stamp = figures::stamp(at, language(cx));
            small(t(cx, key).replace("{value}", &stamp).into())
        });
        let refresh = cx.listener(|hero, _: &ClickEvent, _, cx| hero.read_claude_usage(true, cx));
        let label = t(cx, if usage.busy { "refreshing" } else { "refresh" });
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
                    (!usage.busy).then_some(refresh),
                    cx,
                )
                .flex_none(),
            );
        let card = frame(cx).py(px(10.)).gap(px(8.)).child(top);
        let card = card.when(usage.failed && !usage.busy, |card| {
            let error = words(local_copy(UNREAD, cx), cx);
            card.child(error.text_color(p.alias_state_error_primary))
        });
        if usage.at.is_none() {
            let reading = !usage.failed || usage.busy;
            return Some(card.when(reading, |card| {
                card.child(words(t(cx, "usageLoading").into(), cx))
            }));
        }
        if usage.windows.is_empty() {
            return Some(card.child(words(local_copy(NO_LIMITS, cx), cx)));
        }
        let now = now();
        let tiles = usage.windows.iter().map(|window| tile(window, now, cx));
        let paced = usage.windows.iter().any(|w| w.even(now).is_some());
        Some(
            card.child(div().flex().flex_wrap().gap(px(6.)).children(tiles))
                .when(paced, |card| card.child(small(local_copy(PACE, cx)))),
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
    div()
        .flex()
        .flex_col()
        .flex_grow()
        .flex_basis(px(190.))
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
}
