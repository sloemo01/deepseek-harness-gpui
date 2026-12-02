//! Sign-in dialog host: owns the shared `AccountUi` entity and drives the
//! `account/*` Host methods that its commands request.

use std::time::Duration;

use dsh_client_ui_settings_account::units::u152b::{AccountUi, Attempt, Command, Identity, Phase};
use gpui::{AppContext, Context, Entity, IntoElement, Render, SharedString, Window};
use serde_json::{Value, json};

use super::Hero;
use crate::transport;

/// Seconds between `account/getState` reads while a sign-in attempt is open.
const POLL_INTERVAL: Duration = Duration::from_secs(1);
/// Upper bound on one attempt's polling; the Host expires attempts earlier.
const POLL_LIMIT: u32 = 600;

/// The account dialog contribution and its Host request state.
pub(super) struct Account {
    pub(super) ui: Entity<AccountUi>,
    /// Root-level view that paints the dialog layer above the work area.
    pub(super) overlay: Entity<Overlay>,
    polling: bool,
}

/// View wrapper because `AccountUi` paints through `render_shell_overlay`.
pub(super) struct Overlay {
    ui: Entity<AccountUi>,
}

impl Render for Overlay {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.ui
            .update(cx, |ui, cx| ui.render_shell_overlay(window, cx))
    }
}

impl Account {
    pub(super) fn new(cx: &mut Context<Hero>) -> Self {
        let ui = cx.new(|_| AccountUi::new(dsh_ui_prelude::Locale::En, false));
        let overlay = cx.new({
            let ui = ui.clone();
            move |_| Overlay { ui }
        });
        Self {
            ui,
            overlay,
            polling: false,
        }
    }
}

/// Client metadata that every account request carries.
fn client_metadata() -> Value {
    let offset_minutes = js_sys::Date::new_0().get_timezone_offset();
    json!({
        "version": env!("DSH_PACKAGE_VERSION"),
        "locale": dsh_ui_prelude::Locale::En.code(),
        "timezoneOffsetSeconds": (-offset_minutes * 60.0) as i64,
    })
}

fn page_origin() -> String {
    web_sys::window()
        .and_then(|window| window.location().origin().ok())
        .unwrap_or_default()
}

/// Port of the native `account_identity`: the Host view reduced to dialog input.
fn identity(state: &Value) -> Option<Identity> {
    let links = state.get("links")?;
    let usage = links.get("usageUrl").and_then(Value::as_str)?.to_owned();
    let top_up = links.get("topUpUrl").and_then(Value::as_str)?.to_owned();
    let account_url = usage.strip_suffix("/usage").unwrap_or(&usage).to_owned();
    let signed_in = state.get("status").and_then(Value::as_str) == Some("credential-stored");
    let attempt = state.get("attempt").and_then(|attempt| {
        if attempt.is_null() {
            return None;
        }
        let phase = match attempt.get("phase").and_then(Value::as_str)? {
            "initializing" => Phase::Initializing,
            "waiting-browser" => Phase::WaitingBrowser,
            "exchanging" => Phase::Exchanging,
            "committing" => Phase::Committing,
            "succeeded" => Phase::Succeeded,
            "cancelled" => Phase::Cancelled,
            "expired" => Phase::Expired,
            _ => Phase::Failed,
        };
        Some(Attempt {
            id: SharedString::from(attempt.get("id").and_then(Value::as_str)?.to_owned()),
            authorize_url: attempt
                .get("authorizeUrl")
                .and_then(Value::as_str)
                .map(|value| SharedString::from(value.to_owned())),
            phase,
            no_response: attempt.get("errorCode").and_then(Value::as_str) == Some("no-response"),
        })
    });
    Some(Identity {
        signed_in,
        attempt,
        usage_url: usage.into(),
        top_up_url: top_up.into(),
        account_url: account_url.into(),
    })
}

fn attempt_open(state: &Value) -> bool {
    matches!(
        state
            .get("attempt")
            .and_then(|attempt| attempt.get("phase"))
            .and_then(Value::as_str),
        Some("initializing" | "waiting-browser" | "exchanging" | "committing")
    )
}

pub(super) fn open_url(url: &str) {
    if let Some(window) = web_sys::window() {
        let _ = window.open_with_url_and_target_and_features(url, "_blank", "noopener,noreferrer");
    }
}

impl Hero {
    /// Show the oracle sign-in dialog from the footer account menu.
    pub(super) fn open_sign_in(&mut self, cx: &mut Context<Self>) {
        self.pages.account_menu = false;
        self.account
            .ui
            .update(cx, |ui, cx| ui.set_login_visible(true, cx));
        self.refresh_account(cx);
        cx.notify();
    }

    /// Route one dialog command to its Host request.
    pub(super) fn account_command(
        &mut self,
        command: Command,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match command {
            Command::RefreshAccount | Command::RefreshDetails => self.refresh_account(cx),
            Command::Start { request } => {
                cx.spawn(async move |owner, cx| {
                    let result = transport::unary::<Value>(
                        "account/startSignIn",
                        json!({
                            "client": client_metadata(),
                            "callbackOrigin": page_origin(),
                            "loginSource": "web",
                        }),
                    )
                    .await;
                    let _ = owner.update(cx, |hero, cx| {
                        let ok = result.as_ref().ok().cloned();
                        hero.account.ui.update(cx, |ui, cx| {
                            ui.settle(request, result.map(|_| None).map_err(|_| ()), cx)
                        });
                        if let Some(state) = ok {
                            hero.apply_account_state(&state, cx);
                        }
                    });
                })
                .detach();
            }
            Command::Cancel { request, attempt } => {
                cx.spawn(async move |owner, cx| {
                    let result = transport::unary::<Value>(
                        "account/cancelSignIn",
                        json!({ "attemptId": attempt.as_str() }),
                    )
                    .await;
                    let _ = owner.update(cx, |hero, cx| {
                        let ok = result.as_ref().ok().cloned();
                        hero.account.ui.update(cx, |ui, cx| {
                            ui.settle(request, result.map(|_| None).map_err(|_| ()), cx)
                        });
                        if let Some(state) = ok {
                            hero.apply_account_state(&state, cx);
                        }
                    });
                })
                .detach();
            }
            Command::CheckRunning { request } => {
                cx.spawn(async move |owner, cx| {
                    let result =
                        transport::unary::<Value>("account/hasRunningAccountTasks", json!({}))
                            .await;
                    let _ = owner.update(cx, |hero, cx| {
                        hero.account.ui.update(cx, |ui, cx| {
                            ui.settle(request, result.map(|_| None).map_err(|_| ()), cx)
                        });
                    });
                })
                .detach();
            }
            Command::SignOut { request } => {
                cx.spawn(async move |owner, cx| {
                    let result = transport::unary::<Value>(
                        "account/signOut",
                        json!({ "client": client_metadata() }),
                    )
                    .await;
                    let _ = owner.update(cx, |hero, cx| {
                        let ok = result.as_ref().ok().cloned();
                        hero.account.ui.update(cx, |ui, cx| {
                            ui.settle(request, result.map(|_| None).map_err(|_| ()), cx)
                        });
                        if let Some(state) = ok {
                            hero.apply_account_state(&state, cx);
                        }
                    });
                })
                .detach();
            }
            Command::OpenExternal(url) | Command::OpenAuthorization { url, .. } => open_url(&url),
            Command::OpenSettings { .. } | Command::UseApiKey { .. } => {
                self.open_settings(window, cx);
            }
            Command::SetLoginVisible(visible) => {
                self.account
                    .ui
                    .update(cx, |ui, cx| ui.set_login_visible(visible, cx));
            }
            _ => {}
        }
    }

    /// Read `account/getState` and publish it to the dialog.
    pub(super) fn refresh_account(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |owner, cx| {
            if let Ok(state) = transport::unary::<Value>("account/getState", json!({})).await {
                let _ = owner.update(cx, |hero, cx| hero.apply_account_state(&state, cx));
            }
        })
        .detach();
    }

    fn apply_account_state(&mut self, state: &Value, cx: &mut Context<Self>) {
        let identity = identity(state);
        self.account.ui.update(cx, |ui, cx| {
            ui.apply_remote_identity(identity, false, true, cx)
        });
        if attempt_open(state) && !self.account.polling {
            self.account.polling = true;
            cx.spawn(async move |owner, cx| {
                for _ in 0..POLL_LIMIT {
                    cx.background_executor().timer(POLL_INTERVAL).await;
                    let Ok(state) = transport::unary::<Value>("account/getState", json!({})).await
                    else {
                        continue;
                    };
                    let open = attempt_open(&state);
                    if owner
                        .update(cx, |hero, cx| {
                            hero.account_apply_polled(&state, cx);
                        })
                        .is_err()
                        || !open
                    {
                        break;
                    }
                }
                let _ = owner.update(cx, |hero, _| hero.account.polling = false);
            })
            .detach();
        }
    }

    fn account_apply_polled(&mut self, state: &Value, cx: &mut Context<Self>) {
        let identity = identity(state);
        self.account.ui.update(cx, |ui, cx| {
            ui.apply_remote_identity(identity, false, true, cx)
        });
    }
}
