//! The quota card of Settings (client-usage.jsx, client-usage-overview.jsx,
//! client-usage-history.jsx, client-account-quota.jsx).
use super::{
    super::Hero,
    controls::Ui,
    figures::{self, amount, number, percent},
    forecast, language,
    quota::{
        CREDITS_FOLD, PROFILE_FOLD, Panel, Report, meter, now, remaining, reset_phase, resets_at,
    },
    t,
};
use dsh_ui_prelude::{
    ActiveTheme,
    hint::{Side, hint},
    icons::icon,
};
use gpui::{AnyElement, App, Context, Div, FontWeight, Window, div, prelude::*, px};
use serde_json::Value;

const HISTORY_FOLD: &str = "codex-usage-history";
const DAY: f64 = 86_400.;

impl Panel {
    /// Windows, overview, history and credits, as far as the account has them.
    pub(super) fn settings_card(&self, ui: &Ui, signed_in: bool) -> AnyElement {
        let cx = ui.cx;
        let p = cx.theme().palette;
        let data = &self.data;
        let windows = data["windows"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        let fetched = data["fetchedAt"].as_i64().filter(|_| signed_in);
        let old = {
            let stale = |reset| forecast::stale(fetched, reset, now(), self.failure.is_some());
            stale(None) || windows.iter().any(|w| stale(w["reset"].as_i64()))
        };
        let updated = fetched.and_then(figures::local).map(|at| {
            let key = if old {
                "usageLastKnown"
            } else {
                "usageUpdated"
            };
            ui.note(t(cx, key).replace("{value}", &figures::stamp(at, language(cx))))
                .text_size(px(11.))
                .when(old, |note| note.text_color(p.alias_label_secondary))
        });
        let mut card = ui.frame().py(px(10.)).gap(px(9.)).child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .min_w_0()
                        .child(
                            div()
                                .text_size(px(14.))
                                .line_height(px(20.))
                                .font_weight(FontWeight::MEDIUM)
                                .child(t(cx, "usage")),
                        )
                        .children(updated),
                )
                .child(ui.plain(
                    "codex-quota-refresh",
                    t(cx, if self.busy { "refreshing" } else { "refresh" }),
                    signed_in && !self.busy,
                    |hero, window, cx| {
                        hero.read_quota(true, window, cx);
                        cx.notify();
                    },
                    ui.owner.clone(),
                )),
        );
        if !signed_in {
            return card.child(empty(ui, "noUsage")).into_any_element();
        }
        if let Some(failure) = &self.failure {
            card = card.child(alert(ui, failure));
        }
        if data["spendReached"] == true {
            card = card.child(alert(ui, t(cx, "spendReached")));
        }
        let credits = self.credits(ui);
        if data.is_null() && self.failure.is_none() {
            card = card.child(empty(ui, "usageLoading"));
        } else if windows.is_empty() && credits.is_none() && self.failure.is_none() {
            card = card.child(empty(ui, "usageEmpty"));
        }
        if !windows.is_empty() {
            let tiles = windows.iter().map(|w| self.tile(w, ui));
            card = card
                .child(div().flex().flex_wrap().gap(px(6.)).children(tiles))
                .children(self.overview(ui))
                .children(self.spent(ui));
        }
        card.children(credits).into_any_element()
    }

    /// One window: pool and percentage, meter, period and reset time.
    fn tile(&self, w: &Value, ui: &Ui) -> Div {
        let cx = ui.cx;
        let p = cx.theme().palette;
        let name = match w["pool"].as_str() {
            Some("codex") => "Codex",
            Some("chatpass") => t(cx, "chatPass"),
            pool => w["name"].as_str().or(pool).unwrap_or_default(),
        };
        tile_box(ui)
            .flex_grow()
            .flex_basis(px(190.))
            .child(line().child(label(ui, name)).child(figure(
                ui,
                format!("{}%", percent(remaining(w), language(cx))),
            )))
            .child(meter(remaining(w), self.ink(w, cx), cx))
            .child(
                line()
                    .text_size(px(11.))
                    .line_height(px(17.))
                    .text_color(p.alias_label_tertiary)
                    .child(w["label"].as_str().unwrap_or_default().to_owned())
                    .child(resets_at(&w["reset"], "resets", cx)),
            )
            .children(self.forecast(w, cx).into_iter().map(|line| {
                div()
                    .text_size(px(12.))
                    .line_height(px(18.))
                    .text_color(p.alias_label_tertiary)
                    .child(line)
            }))
    }

    /// Lifetime figures and the last half year, read when first opened.
    fn overview(&self, ui: &Ui) -> Vec<AnyElement> {
        let cx = ui.cx;
        let lang = language(cx);
        let mut out = vec![
            disclosure(
                ui,
                PROFILE_FOLD,
                t(cx, "overviewTitle"),
                None,
                |hero, window, cx| {
                    hero.read_profile(window, cx);
                },
            )
            .into_any_element(),
        ];
        if !ui.s.open.contains(PROFILE_FOLD) {
            return out;
        }
        let Report { value, busy, error } = &self.profile;
        let mut stats: Vec<(&'static str, String)> = Vec::new();
        let mut add = |key, field: &str, text: &dyn Fn(f64) -> String| {
            stats.extend(value[field].as_f64().map(|n| (key, text(n))));
        };
        let tokens = |n: f64| figures::compact(n, lang);
        let days = |n: f64| t(cx, "overviewDays").replace("{value}", &number(n, 0, lang));
        let share = |n: f64| format!("{}%", percent(n, lang));
        add("overviewLifetime", "lifetimeTokens", &tokens);
        add("overviewPeak", "peakDailyTokens", &tokens);
        add("overviewStreak", "currentStreakDays", &days);
        add("overviewLongestStreak", "longestStreakDays", &days);
        add("overviewThreads", "totalThreads", &|n| number(n, 0, lang));
        let effort = value["mostUsedReasoningEffort"]
            .as_str()
            .unwrap_or_default();
        if !effort.is_empty() {
            let part = value["mostUsedReasoningEffortPercent"].as_f64();
            let part = part.map(|n| format!(" · {}", share(n))).unwrap_or_default();
            stats.push(("overviewEffort", format!("{effort}{part}")));
        }
        let mut add = |key, field: &str, text: &dyn Fn(f64) -> String| {
            stats.extend(value[field].as_f64().map(|n| (key, text(n))));
        };
        add("overviewFast", "fastModePercent", &share);
        add("overviewLongestTurn", "longestRunningTurnSeconds", &|n| {
            duration(n, cx)
        });

        if *busy && value.is_null() {
            out.push(empty(ui, "overviewLoading").into_any_element());
        }
        if let Some(error) = error {
            out.push(alert(ui, error).into_any_element());
        }
        if stats.is_empty() {
            if !value.is_null() {
                out.push(empty(ui, "overviewUnavailable").into_any_element());
            }
            return out;
        }
        let tiles = stats.into_iter().map(|(key, text)| {
            div()
                .flex_grow()
                .flex_basis(px(130.))
                .px(px(10.))
                .py(px(8.))
                .rounded(px(10.))
                .bg(cx.theme().palette.alias_bg_module_platform)
                .child(ui.note(t(cx, key)).text_size(px(11.)))
                .child(
                    div()
                        .text_size(px(15.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(text),
                )
        });
        out.push(
            div()
                .flex()
                .flex_wrap()
                .gap(px(8.))
                .children(tiles)
                .into_any_element(),
        );
        if value["days"]
            .as_array()
            .is_some_and(|days| !days.is_empty())
        {
            out.push(heatmap(value, cx).into_any_element());
        }
        out
    }

    /// What each allowance period went on. Hidden while none is reported.
    fn spent(&self, ui: &Ui) -> Vec<AnyElement> {
        let cx = ui.cx;
        let p = cx.theme().palette;
        let lang = language(cx);
        let Report { value, busy, error } = &self.history;
        let periods = value["periods"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        let chosen = |v: &&Value| period_key(v) == self.period && self.period.is_some();
        let current = |v: &&Value| period_key(v).is_some_and(|(a, b, _)| (a..b).contains(&now()));
        let Some(period) = (periods.iter().find(chosen))
            .or_else(|| periods.iter().find(current))
            .or(periods.first())
        else {
            return Vec::new();
        };
        let mut out = vec![
            disclosure(ui, HISTORY_FOLD, t(cx, "historyTitle"), None, |_, _, _| {})
                .into_any_element(),
        ];
        if !ui.s.open.contains(HISTORY_FOLD) {
            return out;
        }
        let mut pills = div().flex().flex_wrap().items_center().gap(px(6.));
        for (index, item) in periods.iter().enumerate() {
            let Some(key) = period_key(item) else {
                continue;
            };
            let (Some(from), Some(to)) = (figures::local(key.0), figures::local(key.1)) else {
                continue;
            };
            let owner = ui.owner.clone();
            let active = std::ptr::eq(item, period);
            pills = pills.child(
                div()
                    .id(("codex-period", index))
                    .flex()
                    .flex_none()
                    .items_center()
                    .h(px(26.))
                    .px(px(10.))
                    .border_1()
                    .border_color(p.alias_border_l3)
                    .rounded_full()
                    .text_size(px(12.))
                    .cursor_pointer()
                    .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                    .when(active, |pill| {
                        pill.bg(p.alias_interactive_bg_hover)
                            .border_color(p.alias_border_inverted)
                    })
                    .child(format!(
                        "{}–{}",
                        figures::day(from, lang),
                        figures::day(to, lang)
                    ))
                    .on_click(move |_, _, cx| {
                        let _ = owner.update(cx, |hero, cx| {
                            hero.quota.period = Some(key);
                            cx.notify();
                        });
                    }),
            );
        }
        let refresh = ui
            .plain(
                "codex-history-refresh",
                t(
                    cx,
                    if *busy {
                        "historyLoading"
                    } else {
                        "historyRefresh"
                    },
                ),
                !busy,
                |hero, window, cx| hero.read_history(window, cx),
                ui.owner.clone(),
            )
            .h(px(26.))
            .px(px(10.))
            .rounded(px(8.))
            .text_size(px(12.));
        let mut body = div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(line().items_center().child(pills).child(refresh));
        if let Some(error) = error {
            body = body.child(alert(ui, error));
        }
        let used = period["usedPercent"].as_f64();
        body = body.child(match used {
            Some(used) => {
                let mut text = t(cx, "historyUsed").replace("{value}", &part(used, lang));
                if period["complete"] != true {
                    text = format!("{text} {}", t(cx, "historyPartial"));
                }
                div().line_height(px(20.)).child(text)
            }
            None => empty(ui, "historyTotalUnavailable"),
        });
        let mut any = false;
        for (dimension, title) in [
            ("model", "historyBy_model"),
            ("surface", "historyBy_surface"),
            ("thread_source", "historyBy_thread_source"),
            ("turn_trigger", "historyBy_turn_trigger"),
        ] {
            let Some(rows) = period["breakdowns"][dimension]
                .as_array()
                .filter(|rows| !rows.is_empty())
            else {
                continue;
            };
            any = true;
            let share = |row: &Value| row["percent"].as_f64().unwrap_or_default();
            let top = rows
                .iter()
                .map(share)
                .fold(used.unwrap_or_default(), f64::max);
            body = body
                .child(ui.note(t(cx, title)).font_weight(FontWeight::MEDIUM))
                .children(rows.iter().map(|row| {
                    let n = share(row);
                    let name = breakdown(dimension, row["key"].as_str().unwrap_or_default(), cx);
                    let full = if top > 0. { n / top * 100. } else { 0. };
                    let ink = p.alias_brand_primary_new_colorprimary_new_color;
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .text_size(px(12.))
                        .line_height(px(20.))
                        .child(
                            div()
                                .flex_none()
                                .w(gpui::relative(0.32))
                                .truncate()
                                .child(name),
                        )
                        .child(div().flex_1().child(meter(full, ink, cx)))
                        .child(
                            div()
                                .flex_none()
                                .w(px(52.))
                                .text_right()
                                .font_weight(FontWeight::MEDIUM)
                                .child(format!("{}%", part(n, lang))),
                        )
                }));
        }
        if !any {
            body = body.child(empty(ui, "historyNoBreakdown"));
        }
        if let Some(at) = value["asOf"].as_i64().and_then(figures::local) {
            let text = t(cx, "historyAsOf").replace("{date}", &figures::day(at, lang));
            body = body.child(ui.note(text).text_size(px(11.)));
        }
        if value["approximate"] == true {
            body = body.child(ui.note(t(cx, "historyApproximate")).text_size(px(11.)));
        }
        out.push(body.into_any_element());
        out
    }

    /// Extra credits, quota resets and the monthly cap, each counted apart from
    /// the plan. `None` when the account has none of them.
    fn credits(&self, ui: &Ui) -> Option<AnyElement> {
        let cx = ui.cx;
        let lang = language(cx);
        let (credits, cap) = (&self.data["credits"], &self.data["spendLimit"]);
        let resets = self.data["resetCredits"].as_u64().unwrap_or(0);
        if credits.is_null() && cap.is_null() && resets == 0 {
            return None;
        }
        let balance = (!credits.is_null()).then(|| {
            if credits["unlimited"] == true {
                return t(cx, "unlimited").to_owned();
            }
            match credits["balance"].as_str() {
                Some(text) => format!("{} {}", amount(text, lang), t(cx, "creditsUnit")),
                None => t(cx, "unavailable").to_owned(),
            }
        });
        let fold = disclosure(
            ui,
            CREDITS_FOLD,
            t(cx, "creditsFoldTitle"),
            balance.clone(),
            |hero, window, cx| hero.read_resets(window, cx),
        );
        let mut body = div().flex().flex_col().gap(px(9.)).child(fold);
        if !ui.s.open.contains(CREDITS_FOLD) {
            return Some(body.into_any_element());
        }
        let small = |text: String| ui.note(text).text_size(px(11.)).line_height(px(17.));
        body = body.child(small(t(cx, "creditsNote").into()));
        if let Some(balance) = balance {
            body = body
                .child(
                    tile_box(ui)
                        .child(label(ui, t(cx, "creditsBalance")))
                        .child(figure(ui, balance)),
                )
                .children(expiry(credits, ui))
                .when(credits["unlimited"] != true, |body| {
                    body.child(small(t(cx, "creditsAfterAllowance").into()))
                });
            let range = |key: &str| {
                let end = |at: usize| Some(number(credits[key][at].as_f64()?, 0, lang));
                Some(format!("{}–{}", end(0)?, end(1)?))
            };
            if let Some(local) = range("localMessages") {
                let cloud = range("cloudMessages").unwrap_or_else(|| t(cx, "unavailable").into());
                let text = t(cx, "creditsMessages")
                    .replace("{local}", &local)
                    .replace("{cloud}", &cloud);
                body = body.child(small(text));
            }
        }
        if resets > 0 {
            body = body.child(self.resets(resets, ui));
        }
        if !cap.is_null() {
            let left = remaining(cap);
            let spent = |key: &str| amount(cap[key].as_str().unwrap_or_default(), lang);
            body = body.child(
                tile_box(ui)
                    .child(
                        line()
                            .child(label(ui, t(cx, "monthlyCreditLimit")))
                            .child(figure(
                                ui,
                                t(cx, "remaining").replace("{value}", &percent(left, lang)),
                            )),
                    )
                    .child(meter(left, self.ink(&Value::Null, cx), cx))
                    .child(
                        line()
                            .child(small(
                                t(cx, "creditsUsed")
                                    .replace("{used}", &spent("used"))
                                    .replace("{limit}", &spent("limit")),
                            ))
                            .child(small(resets_at(&cap["reset"], "resets", cx))),
                    ),
            );
        }
        Some(body.into_any_element())
    }

    /// Every quota reset, each with its own button, and the confirmation in the
    /// place of the one that was picked.
    fn resets(&self, count: u64, ui: &Ui) -> Div {
        let cx = ui.cx;
        let p = cx.theme().palette;
        let state = &self.reset;
        let listed = self.resets.value["credits"].as_array();
        let rows = listed
            .or_else(|| self.data["resets"].as_array())
            .map(Vec::as_slice)
            .unwrap_or_default();
        let confirming = !state.challenge.is_null();
        let mut list = div().flex().flex_col();
        let mut shown = false;
        for (index, row) in rows.iter().enumerate() {
            let reference = row["ref"].as_str();
            let picked = reference.is_some_and(|id| id == state.credit);
            let divided = div().py(px(12.)).when(index > 0, |row| {
                row.border_t_1().border_color(p.alias_border_l2)
            });
            if confirming && picked {
                shown = true;
                list = list.child(divided.child(self.confirmation(ui)));
                continue;
            }
            let name = match row["name"].as_str() {
                Some(name) if name.eq_ignore_ascii_case("full reset") => t(cx, "resetFull"),
                Some(name) => name,
                None => t(cx, "resetCreditDefaultName"),
            };
            let busy = state.busy && picked;
            let reference = reference.map(str::to_owned);
            list = list.child(
                divided
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(10.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .child(
                                div()
                                    .line_height(px(20.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .truncate()
                                    .child(name.to_owned()),
                            )
                            .child(ui.note(reset_expiry(&row["expiresAt"], cx))),
                    )
                    .child(ui.plain(
                        format!("codex-reset-{index}"),
                        t(cx, if busy { "resetPreparing" } else { "resetUse" }),
                        reference.is_some() && !state.busy && !confirming,
                        move |hero, window, cx| {
                            hero.use_reset(reference.clone(), window, cx);
                        },
                        ui.owner.clone(),
                    )),
            );
        }
        if rows.is_empty() && !confirming {
            let key =
                if self.resets.busy || self.resets.value.is_null() && self.resets.error.is_none() {
                    "resetCreditExpiryLoading"
                } else {
                    "resetCreditExpiryFailed"
                };
            list = list.child(ui.note(t(cx, key)).py(px(12.)));
        }
        // A confirmation left over from before names no listed reset.
        if confirming && !shown {
            list = list.child(div().py(px(12.)).child(self.confirmation(ui)));
        }
        div()
            .flex()
            .flex_col()
            .mt(px(6.))
            .child(
                div()
                    .text_size(px(14.))
                    .line_height(px(20.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(t(cx, "resetCredits")),
            )
            .child(ui.note(t(cx, "resetCreditsHint")).mb(px(10.)))
            .child(
                div()
                    .flex()
                    .pb(px(10.))
                    .border_b_1()
                    .border_color(p.alias_border_l2)
                    .child(
                        div()
                            .flex()
                            .gap(px(6.))
                            .px(px(10.))
                            .py(px(3.))
                            .rounded(px(8.))
                            .bg(p.alias_bg_module_platform)
                            .text_size(px(12.))
                            .line_height(px(18.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(t(cx, "resetAvailableTab"))
                            .child(
                                div()
                                    .font_weight(FontWeight::NORMAL)
                                    .text_color(p.alias_label_secondary)
                                    .child(count.to_string()),
                            ),
                    ),
            )
            .child(list)
            .children(
                self.resets
                    .error
                    .as_ref()
                    .filter(|_| !rows.is_empty())
                    .map(|_| ui.note(t(cx, "resetCreditExpiryFailed"))),
            )
            .when(!state.message.is_empty(), |body| {
                body.child(if state.failed {
                    alert(ui, &state.message)
                } else {
                    div().line_height(px(20.)).child(state.message.clone())
                })
            })
    }

    /// What using the reset means, the check mark it needs and the countdown.
    fn confirmation(&self, ui: &Ui) -> Div {
        let cx = ui.cx;
        let p = cx.theme().palette;
        let state = &self.reset;
        let challenge = &state.challenge;
        let text = |key: &str| challenge[key].as_str().filter(|text| !text.is_empty());
        let full = self.data["windows"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|w| w["pool"] != "code_review" && remaining(w) <= 0.);
        let phase = reset_phase(challenge, now());
        let owner = ui.owner.clone();
        let live = !state.busy;
        let check = div()
            .id("codex-reset-acknowledge")
            .flex()
            .items_start()
            .gap(px(8.))
            .px(px(10.))
            .py(px(9.))
            .rounded(px(8.))
            .bg(p.alias_bg_module_platform)
            .text_size(px(12.))
            .line_height(px(18.))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .mt(px(2.))
                    .size(px(14.))
                    .rounded(px(4.))
                    .border_1()
                    .border_color(p.alias_border_inverted)
                    .when(state.ack, |mark| {
                        mark.bg(p.alias_label_primary)
                            .child(icon("check-outline").size(10.).color(p.alias_bg_layer_2))
                    }),
            )
            .child(div().min_w_0().child(t(cx, "resetAcknowledge")))
            .when(live, |row| {
                row.cursor_pointer().on_click(move |_, _, cx| {
                    let _ = owner.update(cx, |hero, cx| {
                        hero.quota.reset.ack = !hero.quota.reset.ack;
                        cx.notify();
                    });
                })
            });
        let waiting = phase.filter(|wait| *wait > 0);
        let ready = live && state.ack && phase == Some(0);
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                div()
                    .line_height(px(20.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(
                        text("title")
                            .unwrap_or(t(cx, "resetConfirmTitle"))
                            .to_owned(),
                    ),
            )
            .children(text("description").map(|text| ui.note(text.to_owned())))
            .child(ui.note(reset_expiry(&challenge["creditExpiresAt"], cx)))
            .child(
                ui.note(t(
                    cx,
                    if full {
                        "resetWarning"
                    } else {
                        "resetEarlyWarning"
                    },
                ))
                .text_color(p.alias_label_secondary),
            )
            .when(
                challenge["uncertain"] == true && state.message.is_empty(),
                |body| body.child(ui.note(t(cx, "resetUncertain"))),
            )
            .child(check)
            .children(
                waiting
                    .map(|wait| ui.note(t(cx, "resetWait").replace("{count}", &wait.to_string()))),
            )
            .when(phase.is_none(), |body| {
                body.child(alert(ui, t(cx, "resetExpired")))
            })
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(ui.plain(
                        "codex-reset-cancel",
                        t(cx, "cancel"),
                        live,
                        |hero, _, cx| hero.cancel_reset(cx),
                        ui.owner.clone(),
                    ))
                    .child(
                        ui.plain(
                            "codex-reset-final",
                            t(
                                cx,
                                if state.busy {
                                    "resetUsing"
                                } else {
                                    "resetFinal"
                                },
                            ),
                            ready,
                            |hero, window, cx| hero.use_reset(None, window, cx),
                            ui.owner.clone(),
                        )
                        .border_color(p.alias_state_error_primary)
                        .text_color(p.alias_state_error_primary),
                    ),
            )
    }
}

/// A full-width header that opens what follows it; `opened` runs each time.
fn disclosure(
    ui: &Ui,
    id: &'static str,
    title: &str,
    summary: Option<String>,
    opened: impl Fn(&mut Hero, &mut Window, &mut Context<Hero>) + 'static,
) -> gpui::Stateful<Div> {
    let p = ui.cx.theme().palette;
    let owner = ui.owner.clone();
    let chevron = dsh_ui_prelude::icons::disclosure("chevron", ui.s.open.contains(id), 14.);
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(8.))
        .min_h(px(32.))
        .px(px(8.))
        .mx(px(-8.))
        .rounded(px(8.))
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(p.alias_label_secondary)
        .cursor_pointer()
        .hover(move |style| style.bg(p.alias_interactive_bg_hover))
        .child(div().flex_1().min_w_0().child(title.to_owned()))
        .children(summary.map(|summary| ui.note(summary).font_weight(FontWeight::NORMAL)))
        .child(chevron.color(p.alias_label_tertiary))
        .on_click(move |_, window, cx| {
            let _ = owner.update(cx, |hero, cx| {
                let open = &mut hero.subscription.open;
                if !open.remove(id) {
                    open.insert(id);
                    opened(hero, window, cx);
                }
                cx.notify();
            });
        })
}
fn empty(ui: &Ui, key: &'static str) -> Div {
    let p = ui.cx.theme().palette;
    div()
        .p(px(18.))
        .border_1()
        .border_dashed()
        .border_color(p.alias_border_l3)
        .rounded(px(10.))
        .text_center()
        .line_height(px(20.))
        .text_color(p.alias_label_tertiary)
        .child(ui.t(key))
}
pub(super) fn alert(ui: &Ui, text: &str) -> Div {
    div()
        .line_height(px(20.))
        .text_color(ui.cx.theme().palette.alias_state_error_primary)
        .child(text.to_owned())
}
fn line() -> Div {
    div()
        .flex()
        .flex_wrap()
        .items_baseline()
        .justify_between()
        .gap_x(px(10.))
}
fn tile_box(ui: &Ui) -> Div {
    div()
        .flex()
        .flex_col()
        .min_w_0()
        .gap(px(6.))
        .px(px(12.))
        .py(px(9.))
        .rounded(px(10.))
        .bg(ui.cx.theme().palette.alias_bg_module_platform)
}
fn label(ui: &Ui, text: &str) -> Div {
    ui.note(text.to_owned())
        .text_color(ui.cx.theme().palette.alias_label_secondary)
}
fn figure(ui: &Ui, text: String) -> Div {
    div()
        .font_family(ui.cx.theme().typography.code_family.clone())
        .text_size(px(18.))
        .line_height(px(24.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(text)
}

/// The end of a credit balance; stronger in its last thirty days.
fn expiry(credits: &Value, ui: &Ui) -> Option<Div> {
    let cx = ui.cx;
    let at = credits["expiresAt"].as_i64()?;
    let estimated = credits["estimated"] == true;
    // The estimate is a calendar day in UTC, not an instant.
    let day = if estimated {
        let days = jiff::SignedDuration::from_secs(at);
        jiff::civil::date(1970, 1, 1)
            .at(0, 0, 0, 0)
            .checked_add(days)
            .ok()?
    } else {
        figures::local(at)?
    };
    let days = ((at - now()) as f64 / DAY).ceil().max(0.) as i64;
    let key = if days == 0 {
        "creditsExpiredToday"
    } else {
        "creditsExpires"
    };
    let mut text = t(cx, key)
        .replace("{date}", &figures::date(day, language(cx)))
        .replace("{days}", &days.to_string());
    if estimated {
        text = format!("{text} {}", t(cx, "creditsExpiryEstimate"));
    }
    Some(
        ui.note(text)
            .text_size(px(11.))
            .line_height(px(17.))
            .when(days <= 30, |note| {
                note.text_color(cx.theme().palette.alias_label_secondary)
                    .font_weight(FontWeight::MEDIUM)
            }),
    )
}
fn reset_expiry(at: &Value, cx: &App) -> String {
    match at.as_i64().and_then(figures::local) {
        Some(at) => {
            t(cx, "resetCreditExpires").replace("{value}", &figures::named_day(at, language(cx)))
        }
        None => t(cx, "resetCreditExpiryUnknown").into(),
    }
}
/// usage-heatmap.js formatDuration.
fn duration(seconds: f64, cx: &App) -> String {
    let lang = language(cx);
    if seconds >= 3600. {
        t(cx, "overviewHours").replace("{value}", &number(seconds / 3600., 1, lang))
    } else {
        let minutes = (seconds / 60.).round().max(1.);
        t(cx, "overviewMinutes").replace("{value}", &number(minutes, 0, lang))
    }
}
/// A share of a period: whole from ten on, and never a bare zero.
fn part(value: f64, lang: &str) -> String {
    if value > 0. && value < 0.1 {
        format!("<{}", number(0.1, 1, lang))
    } else {
        number(value, if value >= 10. { 0 } else { 1 }, lang)
    }
}
fn breakdown(dimension: &str, key: &str, cx: &App) -> String {
    if dimension == "model" {
        return key.to_owned();
    }
    let label = match key {
        "desktop_app" => "historyDesktopApp",
        "cli" => "historyCli",
        "ide_extension" => "historyIde",
        "web" => "historyWeb",
        "mobile" => "historyMobile",
        "user" => "historyUser",
        "subagent" => "historySubagent",
        "memory_consolidation" => "historyMemory",
        "review" => "historyReview",
        "composer" => "historyComposer",
        "automation" => "historyAutomation",
        _ => return key.replace('_', " "),
    };
    t(cx, label).to_owned()
}
fn period_key(v: &Value) -> Option<(i64, i64, Option<u64>)> {
    Some((
        v["startsAt"].as_i64()?,
        v["endsAt"].as_i64()?,
        v["windowMinutes"].as_u64(),
    ))
}
/// How busy a day was among the days with any use: 0 for none, then quarters.
fn heat(tokens: f64, busy: &[f64]) -> usize {
    if tokens <= 0. || busy.is_empty() {
        return 0;
    }
    let above = |point: &f64| tokens > busy[((busy.len() - 1) as f64 * point) as usize];
    1 + [0.25, 0.5, 0.75]
        .iter()
        .filter(|point| above(point))
        .count()
}
/// One cell a day for the last half year, a column a week.
fn heatmap(report: &Value, cx: &App) -> Div {
    let p = cx.theme().palette;
    let weeks = || report["cells"].as_array().into_iter().flatten();
    let tokens = |day: &Value| day["tokens"].as_f64().unwrap_or_default();
    let mut busy: Vec<f64> = weeks()
        .flat_map(|week| week.as_array().into_iter().flatten())
        .map(tokens)
        .filter(|tokens| *tokens > 0.)
        .collect();
    busy.sort_by(f64::total_cmp);
    let columns = weeks().map(|week| {
        let days = week.as_array().into_iter().flatten().map(|day| {
            let n = tokens(day);
            let date = day["date"].as_str().unwrap_or_default();
            let text = if n > 0. {
                t(cx, "overviewTokens").replace("{value}", &figures::compact(n, language(cx)))
            } else {
                t(cx, "overviewNoUse").to_owned()
            };
            div()
                .relative()
                .w_full()
                .h(px(12.))
                .rounded(px(2.))
                .bg(match heat(n, &busy) {
                    0 => p.alias_border_l3,
                    level => gpui::Rgba {
                        a: [0.3, 0.5, 0.75, 1.][level - 1],
                        ..gpui::rgb(0x0a84ff)
                    },
                })
                .child(
                    hint(format!("day-{date}"), format!("{date}: {text}"), Side::Top)
                        .delay(200)
                        .live(),
                )
        });
        div().flex().flex_col().flex_1().gap(px(3.)).children(days)
    });
    div()
        .flex()
        .w_full()
        .max_w(px(420.))
        .gap(px(3.))
        .children(columns)
}

#[test]
fn busy_days_are_ranked_among_themselves() {
    let busy = [10., 20., 30., 40., 1e9];
    let levels = [0., 10., 20., 30., 40., 1e9].map(|tokens| heat(tokens, &busy));
    assert_eq!(levels, [0, 1, 1, 2, 3, 4]);
    assert_eq!(heat(5., &[5.]), 1);
}
#[test]
fn small_shares_stay_visible() {
    let shares = [0., 0.04, 4.26, 12.6].map(|share| part(share, "en"));
    assert_eq!(shares, ["0", "<0.1", "4.3", "13"]);
}
