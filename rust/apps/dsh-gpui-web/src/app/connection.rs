//! Host event-connection recovery: reconnect backoff and the sidebar pill.

use std::time::Duration;

use dsh_client_ui_core::layout::metrics::motion::cubic_bezier;
use dsh_ui_prelude::metrics::radius;
use dsh_ui_prelude::{ActiveTheme, Localize, icons::icon};
use gpui::{
    AnimationExt as _, Context, InteractiveElement, IntoElement, ParentElement, Styled, Window,
    div, prelude::*, px,
};
use serde_json::{Value, json};


use super::Hero;

/// First reconnect delay and growth, matching `connection/recovery-config.ts`.
const BASE_MS: u64 = 500;
const MAX_MS: u64 = 10_000;
/// How long the "Connected" confirmation stays visible.
const RECOVERED_MS: u64 = 2_000;
/// Minimum time the reconnecting pill stays visible.
const CONNECTING_MIN_MS: f64 = 800.0;

fn opacity_ease(t: f32) -> f32 {
    cubic_bezier((0.0, 0.0, 0.58, 1.0), t)
}

/// Visible connection phase of the main Host event stream.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Link {
    Connected,
    Disconnected,
    Connecting,
    Recovered,
    Fading,
}

/// Delay before reconnect attempt `attempt` (0-based): 50-100% of the capped
/// exponential delay, like `connection/recovery-config.ts`.
fn backoff(attempt: u32) -> Duration {
    let cap = (BASE_MS << attempt.min(8)).min(MAX_MS) as f64;
    Duration::from_millis((cap * (0.5 + 0.5 * crate::platform::random())) as u64)
}

impl Hero {
    /// The mux dropped: show the outage and schedule the next attempt.
    pub(super) fn mux_lost(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self._mux = None;
        self.link_gen += 1;
        let generation = self.link_gen;
        if matches!(self.link, Link::Connected | Link::Fading) {
            self.link_shown_at = crate::platform::date_now();
        }
        self.link = Link::Connecting;
        let delay = backoff(self.link_attempt);
        self.link_attempt += 1;
        // The composer drops controls that need the Host while the link is down.
        self.sync_composer(window, cx);
        self.check_sign_in(window, cx);
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let _ = this.update_in(cx, |this, window, cx| {
                if this.link_gen == generation {
                    this.reconnect(window, cx);
                }
            });
        })
        .detach();
    }

    /// Start a connection attempt now, replacing any pending one.
    pub(super) fn reconnect(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.link_gen += 1;
        self.link = Link::Connecting;
        match Self::open_mux(window, cx) {
            Ok(mux) => self._mux = Some(mux),
            Err(error) => {
                log::warn!("{error}");
                self.mux_lost(window, cx);
            }
        }
        cx.notify();
    }

    /// Read again what one `emit` frame says has changed on the Host.
    pub(super) fn invalidate(
        &mut self,
        frame: &Value,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match frame["event"].as_str().unwrap_or_default() {
            "settings/document-updated" => {
                if frame["args"][0] == "agent-preset-registry" {
                    self.load_presets(window, cx);
                }
                self.load_settings(window, cx);
                if frame["args"][0] == "web" {
                    self.subscription_web_changed(window, cx);
                }
            }
            "web/providers-changed" => self.load_readers(window, cx),
            "claude-code/usage-invalidated" => self.invalidate_claude_usage(window, cx),
            "credentials/record-updated"
            | "credentials/reference-updated"
            | "llm/adapters-updated"
            | "llm/models-updated" => self.load_model_names(window, cx),
            "plugin-manager/changed" => {
                super::plugin_bridge::plugins_changed();
                window.refresh();
                self.load_presets(window, cx);
                self.load_forge_bundle(window, cx);
                self.sync_codex_choices(window, cx);
                self.trigger.forget_catalog();
            }
            // The starting Host has looked through every package.
            "plugin-index/ready" => super::plugin_bridge::look_again(),
            "commands/change" | "agent-preset/selected" => self.trigger.forget_catalog(),
            event if super::cordis_panel::REFRESH_EVENTS.contains(&event) => {
                super::cordis_panel::refresh(&cx.to_async());
            }
            _ => {}
        }
    }

    /// The Host answered `ready`: confirm recovery briefly.
    pub(super) fn mux_ready(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let recovering = matches!(self.link, Link::Connecting | Link::Disconnected);
        self.link_attempt = 0;
        self.signed_out = false;
        if !recovering {
            return;
        }
        self.forward_page_event(&json!({ "event": "connection/reset" }), cx);
        // A Host that started again may have other plugins.
        super::plugin_bridge::look_again();
        self.timeline.reconnected();
        self.subagents.reset_live_status();
        self.reconnect_jobs(window, cx);
        // The next sync opens a fresh computer-use roster.
        self.computer_apps = None;
        if let Some(session) = self.turn.session.clone() {
            self.follow_session(session, window, cx);
        }
        // Chats that ended, came or went while the link was down.
        self.refresh_sessions(window, cx);
        self.follow_speech_again(window, cx);
        self.follow_trajectory_again(window, cx);
        self.follow_files_again(window, cx);
        self.retry_composer_preset(window, cx);
        self.link_gen += 1;
        let generation = self.link_gen;
        let hold = (CONNECTING_MIN_MS - (crate::platform::date_now() - self.link_shown_at)).max(0.0);
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(hold as u64))
                .await;
            let shown = this.update_in(cx, |this, window, cx| {
                if this.link_gen != generation {
                    return false;
                }
                this.link = Link::Recovered;
                this.sync_composer(window, cx);
                cx.notify();
                true
            });
            if !shown.unwrap_or(false) {
                return;
            }
            cx.background_executor()
                .timer(Duration::from_millis(RECOVERED_MS))
                .await;
            let fade = this.update(cx, |this, cx| {
                if this.link_gen != generation || this.link != Link::Recovered {
                    return false;
                }
                let fade = !super::motion::reduced();
                this.link = if fade { Link::Fading } else { Link::Connected };
                cx.notify();
                fade
            });
            if fade.unwrap_or(false) {
                cx.background_executor().timer(FADE).await;
                let _ = this.update(cx, |this, cx| {
                    if this.link_gen != generation || this.link != Link::Fading {
                        return;
                    }
                    this.link = Link::Connected;
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// The `ConnectionIndicator` pill; empty while connected.
    pub(super) fn connection_pill(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        crate::diagnostics::set_card_count(
            "connectionPill",
            usize::from(self.link != Link::Connected),
        );
        let p = cx.theme().palette;
        let (fill, ink, glyph, label, key) = match self.link {
            Link::Connected => return None,
            Link::Disconnected => (
                p.alias_state_warn_tertiary,
                p.alias_state_warn_label,
                icon("refresh-outline")
                    .size(14.0)
                    .color(p.alias_state_warn_label)
                    .into_any_element(),
                cx.t("settings", "connection.error"),
                "connection-reconnect",
            ),
            Link::Connecting => (
                p.alias_state_warn_tertiary,
                p.alias_state_warn_label,
                super::live_mark::live_mark(
                    "connection",
                    "wifi-outline",
                    true,
                    14.0,
                    p.alias_state_warn_label.into(),
                )
                .into_any_element(),
                cx.t("settings", "connection.connecting"),
                "connection-restart",
            ),
            Link::Recovered | Link::Fading => (
                p.alias_state_success_tertiary,
                p.alias_state_success_primary,
                icon("check-outline")
                    .size(14.0)
                    .color(p.alias_state_success_primary)
                    .into_any_element(),
                cx.t("settings", "connection.connected"),
                "connection-recovered",
            ),
        };
        let mut border = ink;
        border.a = 0.2;
        let pill = div()
            .id(key)
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.0))
            .h(px(28.0))
            .px(px(8.0))
            .rounded(px(radius::SM))
            .border_1()
            .border_color(border)
            .bg(fill)
            .text_color(ink)
            .text_size(px(12.0))
            .line_height(px(18.0))
            .font_weight(gpui::FontWeight::MEDIUM)
            .child(
                div()
                    .flex()
                    .size(px(14.0))
                    .items_center()
                    .justify_center()
                    .child(glyph),
            )
            .child(
                div()
                    .flex()
                    .child(label)
                    .when(self.link == Link::Connecting, |text| text.child(dots())),
            );
        let pill = if matches!(self.link, Link::Recovered | Link::Fading) {
            pill
        } else {
            pill.cursor_pointer()
                .on_click(cx.listener(|hero, _, window, cx| hero.reconnect(window, cx)))
        };
        Some(if super::motion::reduced() {
            pill.into_any_element()
        } else if self.link == Link::Fading {
            pill.with_animation(
                "connection-fade-out",
                gpui::Animation::new(FADE).with_easing(opacity_ease),
                |pill, t| pill.opacity(1.0 - t),
            )
            .into_any_element()
        } else {
            pill.with_animation(
                if self.link == Link::Recovered {
                    "connection-recovered-enter"
                } else {
                    "connection-warning-enter"
                },
                gpui::Animation::new(FADE).with_easing(opacity_ease),
                |pill, t| pill.opacity(t),
            )
            .into_any_element()
        })
    }
}

/// The trailing "..." in a 1em box: the second and third dots appear at one
/// third and two thirds of a 1.5 s step cycle.
fn dots() -> gpui::AnyElement {
    let dots = div().flex().w(px(12.0));
    if super::motion::reduced() {
        return dots.child("...").into_any_element();
    }
    dots.with_animation(
        "connection-dots",
        gpui::Animation::new(Duration::from_millis(1500)).repeat(),
        move |box_, delta| {
            box_.child(".")
                .child(
                    div()
                        .opacity(if delta >= 0.3333 { 1.0 } else { 0.0 })
                        .child("."),
                )
                .child(
                    div()
                        .opacity(if delta >= 0.6666 { 1.0 } else { 0.0 })
                        .child("."),
                )
        },
    )
    .into_any_element()
}

const FADE: Duration = Duration::from_millis(150);
