//! The quota reading and its place in the composer (client-composer-quota.jsx,
//! usage-controller.js, sidebar-quota.js). Settings draws from the same reading
//! in `usage_card.rs`.
use super::{
    super::{Hero, menu, press},
    figures::{self, percent},
    forecast, language,
    settings::rpc,
    t,
};
use dsh_ui_prelude::morph::morph;
use dsh_ui_prelude::{
    ActiveTheme,
    hint::{Side, hint},
};
use gpui::{AnyElement, App, Context, SharedString, WeakEntity, Window, div, prelude::*, px};
use serde_json::{Value, json};
use std::{rc::Rc, time::Duration};
#[derive(Default, Clone)]
pub(crate) struct Panel {
    pub mode: String,
    /// The last good reading. A failed one leaves it in place.
    pub(super) data: Rc<Value>,
    /// `data` is from the last launch: read it again.
    pub(super) cached: bool,
    /// Why the newest reading failed.
    pub(super) failure: Option<String>,
    pub(super) busy: bool,
    /// A refresh was asked for while another reading was running.
    again: bool,
    poll: u64,
    pub(super) generation: u64,
    popup: Popup,
    pub(super) profile: Report,
    pub(super) history: Report,
    pub(super) resets: Report,
    pub(super) period: Option<(i64, i64, Option<u64>)>,
    pub(super) reset: Reset,
}
/// A report read beside the quota itself.
#[derive(Default, Clone)]
pub(super) struct Report {
    pub value: Rc<Value>,
    pub busy: bool,
    pub error: Option<String>,
}
/// Using one quota reset: the confirmation in progress and the last result.
#[derive(Default, Clone)]
pub(super) struct Reset {
    /// The reset that was picked, by the host's reference.
    pub credit: String,
    pub challenge: Rc<Value>,
    pub ack: bool,
    pub busy: bool,
    pub message: String,
    pub failed: bool,
}
pub(crate) fn normal(s: &str) -> String {
    s.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-")
        .to_ascii_lowercase()
}
/// The windows that limit `model`, shortest first (sidebar-quota.js:24-38).
fn windows<'a>(data: &'a Value, model: &str) -> Vec<&'a Value> {
    let id = normal(model);
    let Some(rows) = data["windows"].as_array() else {
        return Vec::new();
    };
    let names = |w: &Value| {
        [
            normal(w["pool"].as_str().unwrap_or_default()),
            normal(w["name"].as_str().unwrap_or_default()),
        ]
    };
    let exact = !id.is_empty() && rows.iter().any(|w| names(w).contains(&id));
    let mut found: Vec<_> = rows
        .iter()
        .filter(|w| {
            if exact {
                names(w).contains(&id)
            } else if id == "gpt-reserve" {
                false
            } else if id.split('-').any(|s| s == "spark") {
                names(w).iter().any(|n| n.split('-').any(|s| s == "spark"))
            } else {
                w["pool"] == "codex"
            }
        })
        .collect();
    found.sort_by_key(|w| w["seconds"].as_i64());
    found
}
/// The name a window has in the composer (client-composer-quota.jsx shortWindow).
fn short_name(seconds: i64, cx: &App) -> String {
    let tenths = |unit: f64| percent(seconds as f64 / unit, "en");
    match seconds {
        604_741..=604_859 => t(cx, "quotaShortWeek").into(),
        86_341..=86_459 => t(cx, "quotaShortDay").into(),
        s if s < 86_400 => format!("{}h", tenths(3_600.)),
        _ => format!("{}d", tenths(86_400.)),
    }
}
/// The windows the composer has `room` for beside the model name, and their
/// width. The shortest window always shows; the longer ones give way.
fn fitting(widths: &[f32], room: f32) -> (usize, f32) {
    let mut used = CHIP_PAD * 2. + widths.first().copied().unwrap_or_default();
    let mut count = widths.len().min(1);
    for width in widths.iter().skip(1) {
        if used + CHIP_GAP + width > room {
            break;
        }
        used += CHIP_GAP + width;
        count += 1;
    }
    (count, used)
}
const CHIP_PAD: f32 = 5.;
const CHIP_GAP: f32 = 9.;
/// Between a window's name and its value.
const CHIP_SPACE: f32 = 5.;
const CHIP_BAR: f32 = 40.;
/// The width the model name keeps before a longer window may show.
pub(crate) const MODEL_ROOM: f32 = 150.;
/// How long the card stays while the pointer crosses to it.
const HOVER_GRACE: Duration = Duration::from_millis(150);

#[derive(Clone, Default)]
pub(crate) struct Popup {
    pub(crate) open: bool,
    /// Opened by a click, so it outlives the pointer.
    pinned: bool,
    hover: u64,
}

#[derive(Clone, Copy)]
pub(crate) enum ChipSource {
    Subscription,
    Claude,
}

pub(crate) struct ChipWindow {
    pub key: String,
    pub seconds: i64,
    pub short: Option<SharedString>,
    /// `None` while the limit has started again and is not read yet.
    pub left: Option<f64>,
    pub warning: bool,
}

impl ChipSource {
    fn popup(self, hero: &mut Hero) -> &mut Popup {
        match self {
            Self::Subscription => &mut hero.quota.popup,
            Self::Claude => &mut hero.settings.claude_code.usage.popup,
        }
    }

    fn press_id(self) -> &'static str {
        match self {
            Self::Subscription => "codex-quota",
            Self::Claude => "claude-quota",
        }
    }

    fn detail_id(self) -> &'static str {
        match self {
            Self::Subscription => "quota-details",
            Self::Claude => "claude-quota-details",
        }
    }

    pub(crate) fn show(self, hero: &mut Hero, open: bool, pinned: bool, window: &mut Window, cx: &mut Context<Hero>) -> bool {
        let popup = self.popup(hero);
        let was = popup.open;
        popup.hover += 1;
        popup.open = open;
        popup.pinned = pinned;
        if was != open {
            if open && matches!(self, Self::Claude) {
                hero.look_at_claude_usage(window, cx);
            }
            hero.sync_composer(window, cx);
            cx.notify();
        }
        was
    }

    fn hover(self, hero: &mut Hero, inside: bool, window: &mut Window, cx: &mut Context<Hero>) {
        let popup = self.popup(hero);
        popup.hover += 1;
        if popup.pinned {
            return;
        }
        if inside {
            self.show(hero, true, false, window, cx);
            return;
        }
        let hover = popup.hover;
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(HOVER_GRACE).await;
            let _ = this.update_in(cx, |h, window, cx| {
                if self.popup(h).hover == hover {
                    self.show(h, false, false, window, cx);
                }
            });
        }).detach();
    }
}

pub(super) fn remaining(v: &Value) -> f64 {
    v["remaining"].as_f64().unwrap_or(0.).clamp(0., 100.)
}
pub(crate) fn now() -> i64 {
    jiff::Timestamp::now().as_second()
}
/// A meter filled to `left` percent.
pub(crate) fn meter(left: f64, ink: gpui::Rgba, cx: &App) -> gpui::Div {
    div()
        .w_full()
        .h(px(4.))
        .rounded_full()
        .bg(cx.theme().palette.alias_border_l3)
        .child(
            div()
                .w(gpui::relative(left as f32 / 100.))
                .h_full()
                .rounded_full()
                .bg(ink),
        )
}
pub(super) const USAGE: &str = "codexSubscription/usage";
const PROFILE: &str = "codexSubscription/usage.profile";
const HISTORY: &str = "codexSubscription/usage.history";
const INSPECT: &str = "codexSubscription/reset-credit.inspect";
const PREPARE: &str = "codexSubscription/reset-credit.prepare";
const CONSUME: &str = "codexSubscription/reset-credit.consume";
/// Seconds until a prepared reset may be used; `None` once it has expired.
pub(super) fn reset_phase(v: &Value, now: i64) -> Option<i64> {
    (now <= v["expiresAt"].as_i64()?).then_some(v["readyAt"].as_i64()?.saturating_sub(now).max(0))
}
/// The collapsibles of the Settings card whose contents are read when opened.
pub(super) const PROFILE_FOLD: &str = "codex-usage-profile";
pub(super) const CREDITS_FOLD: &str = "codex-usage-credits";
impl Panel {
    /// What the composer shows, for the next launch.
    pub(crate) fn cache(&self) -> Option<Value> {
        self.data["windows"].as_array()?;
        Some(json!({ "windows": self.data["windows"], "fetchedAt": self.data["fetchedAt"] }))
    }
    /// The quota of the last launch, without the windows that began anew.
    pub(crate) fn from_cached(mode: &str, data: Option<&Value>, now: i64) -> Self {
        let mut data = data.cloned().unwrap_or_default();
        if let Some(windows) = data["windows"].as_array_mut() {
            windows.retain(|window| window["reset"].as_i64().is_none_or(|reset| reset > now));
        }
        Self { mode: mode.to_owned(), data: Rc::new(data), cached: true, ..Self::default() }
    }
}
impl Hero {
    pub(crate) fn invalidate_quota(&mut self) {
        self.quota = Panel {
            mode: std::mem::take(&mut self.quota.mode),
            generation: self.quota.generation + 1,
            ..Default::default()
        };
    }
    /// Shows or hides the composer's quota card. Returns whether it was open.
    pub(crate) fn show_quota(
        &mut self,
        open: bool,
        pinned: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        ChipSource::Subscription.show(self, open, pinned, window, cx)
    }
    /// Follows the composer's display setting. Alerts and the forecast are worked
    /// out with the reading, so another setting needs a new one.
    pub(crate) fn quota_mode(&mut self, mode: String, window: &Window, cx: &mut Context<Self>) {
        let changed = self.quota.mode != mode;
        self.quota.mode = mode;
        let cached = std::mem::take(&mut self.quota.cached);
        if self.quota_wanted() && (changed || cached || self.quota.data.is_null()) {
            self.read_quota(changed && !cached && !self.quota.data.is_null(), window, cx);
        }
    }
    /// Whether anything on screen shows the quota.
    fn quota_wanted(&self) -> bool {
        matches!(self.quota.mode.as_str(), "bar" | "percent" | "forecast")
            || self.subscription_visible()
    }
    /// Reads the quota, and again whenever the reading asks for it
    /// (usage-controller.js).
    pub(crate) fn read_quota(&mut self, force: bool, window: &Window, cx: &mut Context<Self>) {
        let q = &mut self.quota;
        if q.busy {
            q.again |= force;
            return;
        }
        q.poll += 1;
        q.busy = true;
        let (poll, generation) = (q.poll, q.generation);
        cx.spawn_in(window, async move |this, cx| {
            let result = rpc(USAGE, json!({"force":force})).await;
            let mut delay = None;
            let _ = this.update_in(cx, |h, window, cx| {
                let q = &mut h.quota;
                if q.generation != generation {
                    return;
                }
                q.busy = false;
                match result {
                    Ok(value) => {
                        q.data = Rc::new(value);
                        q.failure = None;
                    }
                    Err(error) if error.is_empty() => {
                        q.failure = Some(t(cx, "usageRefreshFailed").into());
                    }
                    Err(error) => q.failure = Some(error),
                }
                let failed = q.failure.is_some();
                if std::mem::take(&mut q.again) {
                    h.read_quota(true, window, cx);
                } else {
                    delay = Some(q.data["cadence"].as_u64().unwrap_or(60));
                }
                if h.subscription_visible() {
                    h.read_reports(force, window, cx);
                    if force || failed {
                        h.read_account_rows(false, window, cx);
                    }
                }
                h.sync_composer(window, cx);
                cx.notify();
            });
            let Some(seconds) = delay else { return };
            cx.background_executor()
                .timer(Duration::from_secs(seconds.clamp(5, 300)))
                .await;
            let _ = this.update_in(cx, |h, window, cx| {
                let q = &h.quota;
                if q.generation == generation && q.poll == poll && h.quota_wanted() {
                    h.read_quota(false, window, cx);
                }
            });
        })
        .detach();
    }
    /// The reports below the quota, as far as they are open. The history is read
    /// in any case: without reported periods it is not offered at all.
    pub(super) fn read_reports(&mut self, force: bool, window: &Window, cx: &mut Context<Self>) {
        self.read_report(HISTORY, force, window, cx);
        if self.subscription.open.contains(PROFILE_FOLD) && self.quota.profile.value.is_null() {
            self.read_report(PROFILE, false, window, cx);
        }
        if self.subscription.open.contains(CREDITS_FOLD) {
            self.read_report(INSPECT, false, window, cx);
        }
    }
    pub(super) fn read_profile(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.quota.profile.value.is_null() {
            self.read_report(PROFILE, false, window, cx);
        }
    }
    pub(super) fn read_history(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.read_report(HISTORY, true, window, cx);
    }
    pub(super) fn read_resets(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.read_report(INSPECT, false, window, cx);
    }
    fn read_report(
        &mut self,
        method: &'static str,
        force: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        fn slot<'a>(q: &'a mut Panel, method: &str) -> &'a mut Report {
            match method {
                PROFILE => &mut q.profile,
                HISTORY => &mut q.history,
                _ => &mut q.resets,
            }
        }
        // Reading the list again would make the reset being confirmed unknown.
        let confirming = !self.quota.reset.challenge.is_null() || self.quota.reset.busy;
        if method == INSPECT
            && (confirming || self.quota.data["resetCredits"].as_u64().unwrap_or(0) == 0)
        {
            return;
        }
        let generation = self.quota.generation;
        let report = slot(&mut self.quota, method);
        if report.busy {
            return;
        }
        report.busy = true;
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let payload = if method == INSPECT {
                json!({})
            } else {
                json!({"force":force})
            };
            let result = rpc(method, payload).await;
            let _ = this.update_in(cx, |h, window, cx| {
                if h.quota.generation != generation {
                    return;
                }
                let report = slot(&mut h.quota, method);
                report.busy = false;
                match result {
                    // A reset whose result is unknown: ask about that one first.
                    Ok(value) if value["challengeId"].is_string() => {
                        h.confirm_reset(value, window, cx);
                    }
                    Ok(value) => {
                        report.value = Rc::new(value);
                        report.error = None;
                    }
                    Err(error) if error.is_empty() => {
                        report.error = Some(t(cx, "usageRefreshFailed").into());
                    }
                    Err(error) => report.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
    }
    /// Shows the confirmation and keeps its countdown going.
    fn confirm_reset(&mut self, challenge: Value, window: &Window, cx: &mut Context<Self>) {
        let reset = &mut self.quota.reset;
        reset.ack = false;
        reset.challenge = Rc::new(challenge);
        let id = reset.challenge["challengeId"].clone();
        let generation = self.quota.generation;
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let live = this.update(cx, |h, cx| {
                    let challenge = &h.quota.reset.challenge;
                    cx.notify();
                    h.quota.generation == generation
                        && challenge["challengeId"] == id
                        && reset_phase(challenge, now()).is_some()
                });
                if !live.unwrap_or(false) {
                    break;
                }
            }
        })
        .detach();
    }
    pub(super) fn cancel_reset(&mut self, cx: &mut Context<Self>) {
        if !self.quota.reset.busy {
            self.quota.reset = Reset::default();
            cx.notify();
        }
    }
    /// Asks the host to prepare the reset `credit`, or uses the prepared one.
    pub(super) fn use_reset(
        &mut self,
        credit: Option<String>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let generation = self.quota.generation;
        let reset = &mut self.quota.reset;
        if reset.busy {
            return;
        }
        reset.busy = true;
        reset.message.clear();
        let (method, payload) = if let Some(credit) = credit {
            reset.credit = credit;
            (PREPARE, json!({"creditRef":reset.credit}))
        } else {
            let id = &reset.challenge["challengeId"];
            (CONSUME, json!({"challengeId":id,"acknowledged":reset.ack}))
        };
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let result = rpc(method, payload).await;
            let _ = this.update_in(cx, |h, window, cx| {
                if h.quota.generation != generation {
                    return;
                }
                let reset = &mut h.quota.reset;
                reset.busy = false;
                match result {
                    Ok(value) if method == PREPARE => h.confirm_reset(value, window, cx),
                    Ok(value) => {
                        *reset = Reset {
                            message: value["message"].as_str().unwrap_or_default().into(),
                            ..Reset::default()
                        };
                        h.read_quota(true, window, cx);
                    }
                    Err(error) => {
                        reset.failed = true;
                        reset.message = if !error.is_empty() {
                            error
                        } else {
                            // Without an answer nobody knows whether it was used.
                            let lost = method == CONSUME;
                            t(
                                cx,
                                if lost {
                                    "resetUncertain"
                                } else {
                                    "resetFailed"
                                },
                            )
                            .into()
                        };
                        if method == CONSUME && reset.message != t(cx, "resetUncertain") {
                            // Refused, so this confirmation is over.
                            reset.challenge = Rc::default();
                            h.read_resets(window, cx);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
}
impl Panel {
    #[cfg(test)]
    pub(in crate::app) fn fixture_reading(&mut self, data: Value) {
        self.data = Rc::new(data);
    }

    /// The quota beside the model name and the width it takes from `room`.
    pub(crate) fn chip(
        &self,
        model: &str,
        room: f32,
        owner: &WeakEntity<Hero>,
        cx: &App,
    ) -> Option<(f32, AnyElement)> {
        if self.mode == "off" {
            return None;
        }
        let rows = windows(&self.data, model);
        let windows: Vec<_> = rows.iter().map(|w| ChipWindow {
            key: format!("quota-{}", w["seconds"]),
            seconds: w["seconds"].as_i64().unwrap_or_default(),
            short: None,
            left: Some(remaining(w)),
            warning: w["warning"] == true,
        }).collect();
        ChipSource::Subscription.chip(
            &windows, room - MODEL_ROOM, self.mode == "bar",
            (self.popup.open && !rows.is_empty()).then(|| self.details(&rows, owner, cx)), owner, cx,
        )
    }

    /// Every window that limits the model, with its meter and reset time.
    fn details(&self, rows: &[&Value], owner: &WeakEntity<Hero>, cx: &App) -> AnyElement {
        let p = cx.theme().palette;
        let lang = language(cx);
        let body = div().flex().flex_col().gap(px(12.))
            .children(rows.iter().map(|w| {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .justify_between()
                            .gap(px(10.))
                            .child(div().text_color(p.alias_label_secondary).child(w["label"].as_str().unwrap_or_default().to_owned()))
                            .child(
                                div()
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .when(w["warning"] == true, |s| s.text_color(p.alias_state_error_primary))
                                    .child(t(cx, "remaining").replace("{value}", &percent(remaining(w), lang))),
                            ),
                    )
                    .child(meter(remaining(w), self.ink(w, cx), cx))
                    .child(
                        div()
                            .text_size(px(11.))
                            .line_height(px(16.))
                            .text_color(p.alias_label_tertiary)
                            .child(resets_at(&w["reset"], "quotaPopoverResetAt", cx))
                            .children(self.forecast(w, cx)),
                    )
            }))
            .children(self.failure.clone().map(|text| div().text_color(p.alias_state_error_primary).child(text)));
        ChipSource::Subscription.card(t(cx, "quotaDetails"), t(cx, "openSubscriptionSettings"), self.busy, body, owner, cx)
    }
}

impl ChipSource {
    pub(crate) fn chip(
        self, rows: &[ChipWindow], room: f32, bars: bool, details: Option<AnyElement>,
        owner: &WeakEntity<Hero>, cx: &App,
    ) -> Option<(f32, AnyElement)> {
        if rows.is_empty() {
            return None;
        }
        let p = cx.theme().palette;
        let lang = language(cx);
        let measure =
            |text: &str| super::super::md::line_width(text, 12., gpui::FontWeight::MEDIUM, cx);
        let labels: Vec<_> = rows
            .iter()
            .map(|w| {
                let name = w.short.clone().unwrap_or_else(|| short_name(w.seconds, cx).into());
                (name, w.left.map_or("–".to_owned(), |left| format!("{}%", percent(left, lang))))
            })
            .collect();
        let widths: Vec<_> = labels
            .iter()
            .map(|(name, value)| {
                measure(name) + CHIP_SPACE + if bars { CHIP_BAR } else { measure(value) }
            })
            .collect();
        let (shown, width) = fitting(&widths, room);
        let (click, hover) = (owner.clone(), owner.clone());
        let chip = div()
            .relative()
            .id(match self { Self::Subscription => "quota-composer", Self::Claude => "claude-quota-composer" })
            .flex_none()
            .flex()
            .items_center()
            .gap(px(CHIP_GAP))
            .px(px(CHIP_PAD))
            .h(px(28.))
            .rounded(px(dsh_ui_prelude::metrics::radius::SM))
            .text_size(px(12.))
            .line_height(px(20.))
            .font_weight(gpui::FontWeight::MEDIUM)
            .whitespace_nowrap()
            .cursor_pointer()
            .hover(move |s| s.bg(p.alias_interactive_bg_hover))
            .when(details.is_some(), |s| s.bg(p.alias_interactive_bg_hover))
            .children(
                rows.iter()
                    .zip(labels)
                    .take(shown)
                    .map(|(w, (name, value))| {
                        let ink = |plain| match w.warning {
                            true => p.alias_state_error_primary,
                            false => plain,
                        };
                        div()
                            .flex()
                            .items_center()
                            .gap(px(CHIP_SPACE))
                            .child(div().text_color(ink(p.alias_label_caption)).child(name))
                            .child(if bars {
                                let bar = meter(w.left.unwrap_or_default(), ink(p.alias_label_secondary), cx);
                                div().w(px(CHIP_BAR)).child(bar)
                            } else {
                                div().text_color(ink(p.alias_label_secondary)).child(morph(w.key.clone(), value))
                            })
                    }),
            )
            .on_hover(move |inside, window, cx| {
                let _ = hover.update(cx, |h, cx| self.hover(h, *inside, window, cx));
            })
            .on_click(move |event, window, cx| {
                cx.stop_propagation();
                if press::closed_by(self.press_id(), event) {
                    return;
                }
                let _ = click.update(cx, |h, cx| {
                    let show = !self.popup(h).pinned;
                    self.show(h, show, show, window, cx);
                });
            })
            .when_some(details, |chip, details| {
                chip.child(
                    div().absolute().top_0().right_0().child(
                        gpui::deferred(
                            gpui::anchored()
                                .anchor(gpui::Corner::BottomRight)
                                .snap_to_window_with_margin(px(12.))
                                .child(div().pb(px(8.)).child(crate::app::motion::menu(self.detail_id(), details))),
                        )
                        .with_priority(3),
                    ),
                )
            });
        Some((width, chip.into_any_element()))
    }
    pub(crate) fn card(
        self, title: impl Into<SharedString>, settings_label: impl Into<SharedString>, busy: bool,
        body: impl IntoElement, owner: &WeakEntity<Hero>, cx: &App,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let (hover, out, refresh, settings) =
            (owner.clone(), owner.clone(), owner.clone(), owner.clone());
        let (refresh_id, tip_id, settings_id) = match self {
            Self::Subscription => ("quota-refresh", "quota-refresh-tip", "quota-settings"),
            Self::Claude => ("claude-quota-refresh", "claude-quota-refresh-tip", "claude-quota-settings"),
        };
        menu::card(cx)
            .id(self.detail_id())
            .w(px(280.))
            .p(px(12.))
            .gap(px(12.))
            .text_size(px(12.))
            .line_height(px(18.))
            .font_weight(gpui::FontWeight::NORMAL)
            .whitespace_normal()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_size(px(13.))
                    .line_height(px(20.))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .child(title.into())
                    .child(
                        div()
                            .id(refresh_id)
                            .relative()
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(24.))
                            .rounded(px(6.))
                            .when(busy, |button| button.opacity(0.4))
                            .when(!busy, |button| {
                                button
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(p.alias_interactive_bg_hover))
                                    .on_click(move |_, window, cx| {
                                        cx.stop_propagation();
                                        let _ = refresh.update(cx, |h, cx| {
                                            match self {
                                                Self::Subscription => h.read_quota(true, window, cx),
                                                Self::Claude => h.read_claude_usage(crate::app::claude_code::usage::Look::Now, window, cx),
                                            }
                                            h.sync_composer(window, cx);
                                            cx.notify();
                                        });
                                    })
                            })
                            .child(
                                dsh_ui_prelude::icons::icon("refresh-outline")
                                    .size(14.)
                                    .color(p.alias_label_tertiary),
                            )
                            .child(
                                hint(
                                    tip_id,
                                    t(cx, if busy { "refreshing" } else { "refresh" }).to_owned(),
                                    Side::Top,
                                )
                                .delay(300)
                                .live(),
                            ),
                    ),
            )
            .child(body)
            .child(
                div()
                    .id(settings_id)
                    .flex()
                    .items_center()
                    .justify_between()
                    .h(px(30.))
                    .mx(px(-6.))
                    .mb(px(-6.))
                    .px(px(6.))
                    .rounded(px(6.))
                    .cursor_pointer()
                    .text_color(p.alias_label_secondary)
                    .hover(move |s| s.bg(p.alias_interactive_bg_hover))
                    .child(settings_label.into())
                    .child(
                        dsh_ui_prelude::icons::icon("chevron-right-outline")
                            .size(12.)
                            .color(p.alias_label_caption),
                    )
                    .on_click(move |_, window, cx| {
                        cx.stop_propagation();
                        let _ = settings.update(cx, |h, cx| {
                            self.show(h, false, false, window, cx);
                            match self {
                                Self::Subscription => {
                                    h.open_settings(window, cx);
                                    h.visit_subscription(false, window, cx);
                                }
                                Self::Claude => h.open_settings_at("claude-code", window, cx),
                            }
                        });
                    }),
            )
            .on_hover(move |inside, window, cx| {
                let _ = hover.update(cx, |h, cx| self.hover(h, *inside, window, cx));
            })
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(|_, _, cx| cx.stop_propagation())
            .on_mouse_down_out(move |event, window, cx| {
                let _ = out.update(cx, |h, cx| {
                    if self.popup(h).pinned {
                        press::dismissed(self.press_id(), event.position);
                        self.show(h, false, false, window, cx);
                    }
                });
            })
            .into_any_element()
    }
}

impl Panel {
    /// Red once the window has raised an alert.
    pub(super) fn ink(&self, w: &Value, cx: &App) -> gpui::Rgba {
        let p = cx.theme().palette;
        if w["warning"] == true {
            p.alias_state_error_primary
        } else {
            p.alias_brand_primary_new_colorprimary_new_color
        }
    }
    /// What the forecast says about a window, when it is switched on.
    pub(super) fn forecast(&self, w: &Value, cx: &App) -> Vec<gpui::Div> {
        if self.mode != "forecast" || w["pool"] == "chatpass" {
            return Vec::new();
        }
        let reading = forecast::Reading {
            forecast: &w["forecast"],
            fetched: self.data["fetchedAt"].as_i64(),
            now: now(),
            reset: w["reset"].as_i64(),
            remaining: remaining(w),
            seconds: w["seconds"].as_f64().unwrap_or_default(),
            failed: self.failure.is_some(),
        };
        let p = cx.theme().palette;
        forecast::lines(&reading, language(cx), &figures::local)
            .into_iter()
            .map(|line| {
                div()
                    .when(line.outlook, |row| row.text_color(p.alias_label_secondary))
                    .children(line.text.split('\n').map(str::to_owned))
            })
            .collect()
    }
}
/// When a window starts again, in the words of `key`.
pub(crate) fn resets_at(at: &Value, key: &'static str, cx: &App) -> String {
    match at.as_i64().and_then(figures::local) {
        Some(at) => t(cx, key).replace("{value}", &figures::moment(at, language(cx))),
        None => t(cx, "resetUnknown").into(),
    }
}

#[gpui::test]
fn changing_accounts_keeps_the_quota_display_mode(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
        dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
        dsh_ui_prelude::components::InputModality::init(cx);
    });
    let (hero, cx) = cx.add_window_view(Hero::new);
    hero.update_in(cx, |hero, _, _| {
        for mode in ["off", "bar"] {
            hero.quota = Panel::from_cached(mode, Some(&json!({"windows":[{"remaining":23}]})), 0);
            hero.quota.busy = true;
            hero.quota.generation = 3;
            hero.invalidate_quota();
            assert_eq!(hero.quota.mode, mode, "display mode belongs to the preference, not the account");
            assert_eq!(hero.quota.generation, 4);
            assert!(hero.quota.data.is_null() && !hero.quota.busy && !hero.quota.cached);
        }
    });
}

#[test]
fn reset_confirmation_waits_and_expires() {
    let c = json!({"readyAt":105,"expiresAt":160});
    assert_eq!(reset_phase(&c, 100), Some(5));
    assert_eq!(reset_phase(&c, 105), Some(0));
    assert_eq!(reset_phase(&c, 161), None);
}
#[test]
fn the_weekly_window_gives_way_to_the_model_name() {
    let widths = [45., 50.];
    assert_eq!(fitting(&widths, 200.), (2, 114.));
    assert_eq!(fitting(&widths, 113.), (1, 55.));
    assert_eq!(fitting(&widths, -40.), (1, 55.));
}
#[test]
fn each_model_has_its_own_pool() {
    let v = json!({"windows":[{"pool":"codex","remaining":90,"seconds":604800},{"pool":"codex","remaining":28,"seconds":18000},{"pool":"spark","remaining":47}]});
    let left = |model| {
        windows(&v, model)
            .into_iter()
            .map(remaining)
            .collect::<Vec<_>>()
    };
    assert!(left("gpt-reserve").is_empty());
    assert_eq!(left("gpt-spark"), [47.]);
    assert_eq!(left("gpt"), [28., 90.]);
}
