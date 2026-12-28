//! Sign-in dialog host: owns the shared `AccountUi` entity and drives the
//! `account/*` Host methods that its commands request.

use std::time::Duration;

use dsh_client_ui_settings_account::units::u152b::{
    AccountUi, Attempt, Balance, Command, Identity, Phase, Profile, Query, SignOutImpact, Wallet,
};
use dsh_client_ui_account_notifications::units::u140a::{
    self as notifications, ABSENT_POLL_INTERVAL_MS, AccountNotification, Batch, CardCopy, Controller,
    Interaction, NoticeStack, Poll,
};
use dsh_ui_prelude::{ActiveTheme, Localize};
use gpui::{AppContext, Context, Entity, IntoElement, Render, SharedString, Window};
use serde_json::{Value, json};

use super::Hero;
use crate::transport;

/// Reads of the account state before a failing one is left to the next occasion.
const READ_TRIES: usize = 5;
/// Seconds between `account/getState` reads while a sign-in attempt is open.
const POLL_INTERVAL: Duration = Duration::from_secs(1);
/// Upper bound on one attempt's polling; the Host expires attempts earlier.
const POLL_LIMIT: u32 = 600;

/// The account dialog contribution and its Host request state.
pub(super) struct Account {
    pub(super) ui: Entity<AccountUi>,
    /// Root-level view that paints the dialog layer above the work area.
    pub(super) overlay: Entity<Overlay>,
    /// Signed-in footer launchers: the wide sidebar row and the narrow rail button.
    pub(super) launchers: [Entity<Launcher>; 2],
    polling: bool,
    login: BrowserLogin,
    /// Account notification cards shown above the sidebar launcher.
    notices: Entity<NoticeStack>,
    _notice_events: gpui::Subscription,
    /// Profile picture URL the shown avatar was loaded from.
    avatar_source: Option<String>,
}

/// Port of the oracle `BrowserLogin`: a tab opened during the user's click and
/// navigated to the authorization page once the Host returns it.
#[derive(Default)]
struct BrowserLogin {
    popup: Option<crate::platform::BrowserPopup>,
    attempt: Option<String>,
    navigated: bool,
}

impl BrowserLogin {
    /// Preopen a tab during the click; a blocked popup leaves the copy-link route.
    fn begin(&mut self) {
        self.dispose();
        self.popup = crate::platform::preopen_popup();
    }

    /// Bind the preopened tab to the attempt the start request returned.
    fn follow(&mut self, state: &Value, dark: bool) {
        self.attempt = state
            .pointer("/attempt/id")
            .and_then(Value::as_str)
            .map(str::to_owned);
        self.update(state, dark);
    }

    /// Navigate or close the tab as its attempt advances.
    fn update(&mut self, state: &Value, dark: bool) {
        let attempt = state.get("attempt").filter(|attempt| !attempt.is_null());
        if attempt.and_then(|a| a.get("id")).and_then(Value::as_str) != self.attempt.as_deref() {
            return;
        }
        let Some(attempt) = attempt else { return };
        match attempt.get("phase").and_then(Value::as_str) {
            Some("failed" | "expired" | "cancelled") => self.dispose(),
            Some("succeeded") => {
                // A tab that never reached the authorization page stays blank.
                if !self.navigated
                    && let Some(popup) = &self.popup
                {
                    popup.close();
                }
                self.popup = None;
                self.attempt = None;
            }
            _ => {
                let Some(url) = attempt.get("authorizeUrl").and_then(Value::as_str) else {
                    return;
                };
                if self.navigated {
                    return;
                }
                self.navigated = true;
                if let Some(popup) = self.popup.as_ref().filter(|popup| !popup.closed()) {
                    popup.navigate(&authorize_destination(url, dark));
                }
            }
        }
    }

    fn dispose(&mut self) {
        if let Some(popup) = self.popup.take() {
            popup.close();
        }
        self.attempt = None;
        self.navigated = false;
    }
}

/// The authorization page in the application's resolved color scheme.
fn authorize_destination(url: &str, dark: bool) -> String {
    crate::platform::url_with_theme(url, dark)
}

/// View wrapper that paints the shared signed-in launcher and its menu.
pub(super) struct Launcher {
    ui: Entity<AccountUi>,
    wide: bool,
}

impl Render for Launcher {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let wide = self.wide;
        self.ui.update(cx, |ui, cx| {
            let shortcut = Some(super::shortcuts_web::keys("settings.open")).filter(|k| !k.is_empty());
            ui.set_shell(dsh_ui_prelude::Locale::En, wide, shortcut, false, cx);
            ui.render_menu(window, cx)
        })
    }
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
        let ui = cx.new(|_| {
            let mut ui = AccountUi::new(dsh_ui_prelude::Locale::En, false);
            if cfg!(not(target_arch = "wasm32")) {
                ui.offer_browser_link();
            }
            ui
        });
        let overlay = cx.new({
            let ui = ui.clone();
            move |_| Overlay { ui }
        });
        let launchers = [true, false].map(|wide| {
            let ui = ui.clone();
            cx.new(move |_| Launcher { ui, wide })
        });
        let notices = cx.new(|cx| {
            let mut stack = NoticeStack::new(
                Controller::new(dsh_ui_prelude::Locale::En.code().to_owned()),
                dsh_ui_prelude::Locale::En,
            );
            stack.presentation(dsh_ui_prelude::Locale::En, true, false, cx);
            stack
        });
        let slot = notices.clone();
        ui.update(cx, |ui, cx| {
            ui.set_notifications(Box::new(move |_| slot.clone().into_any_element()), cx)
        });
        let _notice_events = cx.subscribe(&notices, |hero, _, interaction: &Interaction, cx| {
            hero.report_notice(interaction, cx);
        });
        Self {
            ui,
            overlay,
            launchers,
            polling: false,
            login: BrowserLogin::default(),
            notices,
            _notice_events,
            avatar_source: None,
        }
    }
}

/// `account/getNotifications` reply projected for the controller; `None` for
/// null (signed out) or an unreadable reply, which keeps the current cards.
fn notice_batch(value: &Value) -> Option<Batch<CardCopy>> {
    let seconds = value.get("nextPollAfterSeconds")?.as_f64()?;
    let notices: Vec<AccountNotification> =
        serde_json::from_value(value.get("notifications")?.clone()).ok()?;
    Some(Batch {
        notices: notifications::presentation_notices(&notices),
        next_poll_ms: (seconds * 1000.0) as u64,
    })
}

/// Client metadata that every account request carries.
pub(super) fn client_metadata() -> Value {
    json!({
        "version": env!("DSH_PACKAGE_VERSION"),
        "locale": dsh_ui_prelude::Locale::En.code(),
        "timezoneOffsetSeconds": crate::platform::utc_offset_seconds(),
    })
}

fn page_origin() -> String {
    crate::platform::page_origin()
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

fn text(value: &Value, key: &str) -> Option<SharedString> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(|text| SharedString::from(text.to_owned()))
}

/// The signed-in profile picture, read through the host because the shell's
/// content security policy admits no Platform images, decoded to a square.
async fn load_avatar() -> Option<gpui::ImageSource> {
    const SIDE: f64 = 96.0;
    let (status, media, data) =
        crate::transport::http_bytes("GET", "/api/account/avatar", 2 * 1024 * 1024)
            .await
            .ok()?;
    if status != 200 {
        return None;
    }
    let blob = crate::platform::blob_from_bytes(data.as_slice(), &media)?;
    let (drawn, _) = super::attachments::decode(&blob, |width, height| {
        let side = width.min(height);
        vec![(((width - side) / 2.0, (height - side) / 2.0, side, side), (SIDE, SIDE))]
    })
    .await?;
    drawn.into_iter().next().map(gpui::ImageSource::Render)
}

/// `account/getProfile` result: `{status: "ready", value}` or `{status: "failed"}`.
fn profile_query(result: &Value) -> Query<Profile> {
    match (result.get("status").and_then(Value::as_str), result.get("value")) {
        (Some("ready"), Some(value)) => Query::Ready(Profile {
            id: text(value, "id"),
            name: text(value, "name"),
            contact: text(value, "contact"),
            // The renderer cannot fetch Platform images under the shell's CSP;
            // `load_avatar` supplies the picture through the host instead.
            avatar_url: None,
        }),
        _ => Query::Failed,
    }
}

/// `account/getBalance` result: purchased wallets in `value`, granted ones in `bonusWallets`.
fn balance_query(result: &Value) -> Query<Balance> {
    let wallets = |rows: Option<&Value>| -> Option<Vec<Wallet>> {
        rows?
            .as_array()?
            .iter()
            .map(|row| {
                Some(Wallet {
                    balance: row.get("balance")?.as_str()?.to_owned(),
                    cny: row.get("currency")?.as_str()? == "CNY",
                })
            })
            .collect()
    };
    match (
        result.get("status").and_then(Value::as_str),
        wallets(result.get("value")),
        wallets(result.get("bonusWallets")),
    ) {
        (Some("ready"), Some(purchased), Some(granted)) => {
            Query::Ready(Balance { purchased, granted })
        }
        _ => Query::Failed,
    }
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
    crate::platform::open_url(url);
}

impl Hero {
    /// Open the browser version on this app's own Host. The address works once
    /// and grants a session, so it goes to the system alone.
    pub(super) fn open_in_browser(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |owner, cx| {
            let link = transport::unary::<Value>("desktop/browserLink", json!({})).await;
            let url = link.ok().and_then(|link| Some(link.get("url")?.as_str()?.to_owned()));
            let _ = owner.update_in(cx, |hero, window, cx| match url {
                Some(url) => open_url(&url),
                None => {
                    let text = cx.t("settings.account", "openInBrowserFailed");
                    hero.show_warning_toast(text, window, cx);
                }
            });
        })
        .detach();
    }

    /// Show the oracle sign-in dialog from the footer account menu.
    pub(super) fn open_sign_in(&mut self, cx: &mut Context<Self>) {
        self.pages.account_menu = false;
        self.account
            .ui
            .update(cx, |ui, cx| ui.start_sign_in(cx));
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
            Command::RefreshAccount => self.refresh_account(cx),
            Command::RefreshDetails => self.load_account_details(cx),
            Command::Contact => super::more_menu::open_contact_form(),
            Command::OpenInBrowser => self.open_in_browser(window, cx),
            Command::UseOnPhone => self.open_phone_dialog(window, cx),
            Command::Start { request } => {
                self.account.login.begin();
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
                        match ok {
                            Some(state) => {
                                let dark = cx.theme().appearance.is_dark();
                                hero.account.login.follow(&state, dark);
                                hero.apply_account_state(&state, cx);
                            }
                            None => hero.account.login.dispose(),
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
                    let impact = match result {
                        Ok(Value::Bool(true)) => Ok(Some(SignOutImpact::Running)),
                        Ok(Value::Bool(false)) => Ok(Some(SignOutImpact::Idle)),
                        _ => Err(()),
                    };
                    let _ = owner.update(cx, |hero, cx| {
                        hero.account
                            .ui
                            .update(cx, |ui, cx| ui.settle(request, impact, cx));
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
            Command::OpenExternal(url) => open_url(&url),
            Command::OpenAuthorization { url, dark } => open_url(&authorize_destination(&url, dark)),
            Command::CopyAuthorization { attempt, url, dark } => {
                let copied = super::session_menu::copy_text(&authorize_destination(&url, dark));
                cx.spawn(async move |owner, cx| {
                    let copied = copied.await;
                    let _ = owner.update(cx, |hero, cx| {
                        hero.account
                            .ui
                            .update(cx, |ui, cx| ui.clipboard_result(&attempt, &url, copied, cx));
                    });
                })
                .detach();
            }
            Command::OpenSettings { .. } => {
                self.open_settings(window, cx);
                if self.account.ui.read(cx).signed_in() {
                    self.settings.section = super::settings::Section::Account;
                }
            }
            Command::UseApiKey { .. } => self.open_settings(window, cx),
            Command::SetLoginVisible(visible) => {
                self.account
                    .ui
                    .update(cx, |ui, cx| ui.set_login_visible(visible, cx));
            }
            _ => {}
        }
    }

    /// Read `account/getState` and publish it to the dialog. Every client of a
    /// Host shows that Host's account, so this runs again with each connection
    /// and whenever the person comes back to the window.
    pub(crate) fn refresh_account(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |owner, cx| {
            for _ in 0..READ_TRIES {
                if let Ok(state) = transport::unary::<Value>("account/getState", json!({})).await {
                    let _ = owner.update(cx, |hero, cx| hero.apply_account_state(&state, cx));
                    break;
                }
                cx.background_executor().timer(POLL_INTERVAL).await;
            }
        })
        .detach();
    }

    fn apply_account_state(&mut self, state: &Value, cx: &mut Context<Self>) {
        self.account_apply_polled(state, cx);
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

    /// Publish one Host state. Profile and balance stay until the sign-in
    /// state changes; a new sign-in reads them again.
    fn account_apply_polled(&mut self, state: &Value, cx: &mut Context<Self>) {
        let dark = cx.theme().appearance.is_dark();
        self.account.login.update(state, dark);
        let identity = identity(state);
        let signed_in = identity.as_ref().is_some_and(|identity| identity.signed_in);
        let was_signed_in = self.account.ui.read(cx).signed_in();
        let changed = signed_in != was_signed_in;
        self.account.ui.update(cx, |ui, cx| {
            ui.apply_remote_identity(identity, false, changed, cx)
        });
        if changed && !signed_in && self.settings.section == super::settings::Section::Account {
            self.settings.section = super::settings::Section::General;
        }
        if signed_in && (changed || self.settings.open) {
            self.load_account_details(cx);
        }
        if changed {
            // Sign-in changes drop the avatar with the other details.
            self.account.avatar_source = None;
            if signed_in {
                self.poll_notices(cx);
            } else {
                self.account
                    .notices
                    .update(cx, |stack, cx| stack.update_controller(|c| c.end(), cx));
            }
        }
    }

    /// Port of the notification lifecycle's poll loop on the browser's timers:
    /// read `account/getNotifications`, wait the Platform's delay, repeat
    /// until the controller ends or restarts the generation.
    fn poll_notices(&mut self, cx: &mut Context<Self>) {
        let stack = self.account.notices.clone();
        let mut poll: Poll = stack.update(cx, |stack, cx| stack.update_controller(|c| c.start(), cx));
        cx.spawn(async move |_, cx| {
            loop {
                let read = transport::unary::<Value>(
                    "account/getNotifications",
                    json!({ "client": client_metadata() }),
                )
                .await;
                let batch = read.ok().and_then(|value| notice_batch(&value));
                let Ok(Some(delay)) = stack.update(cx, |stack, cx| {
                    stack.update_controller(
                        |c| c.settle(&poll, batch, crate::platform::date_now() as i64, ABSENT_POLL_INTERVAL_MS),
                        cx,
                    )
                }) else {
                    break;
                };
                cx.background_executor()
                    .timer(Duration::from_millis(delay.0))
                    .await;
                let Ok(Some(next)) =
                    stack.update(cx, |stack, cx| stack.update_controller(|c| c.next_poll(&poll), cx))
                else {
                    break;
                };
                poll = next;
            }
        })
        .detach();
    }

    /// Report a card interaction; a call to action opens Account settings, as
    /// the oracle's `openAccount` does.
    fn report_notice(&mut self, interaction: &Interaction, cx: &mut Context<Self>) {
        let event = match interaction.event {
            notifications::Event::Displayed => "displayed",
            notifications::Event::CtaClicked => "cta_clicked",
            notifications::Event::Dismissed => "dismissed",
        };
        let args = json!({ "id": interaction.id, "event": event, "client": client_metadata() });
        cx.spawn(async move |_, _| {
            let _ = transport::unary::<Value>("account/reportNotificationEvent", args).await;
        })
        .detach();
        if interaction.event == notifications::Event::CtaClicked {
            self.account.ui.update(cx, |ui, cx| ui.open_account_settings(cx));
        }
    }

    /// Read `account/getProfile` and `account/getBalance` into the account view.
    pub(super) fn load_account_details(&mut self, cx: &mut Context<Self>) {
        let client = client_metadata();
        cx.spawn(async move |owner, cx| {
            let (profile, balance) = futures::join!(
                transport::unary::<Value>("account/getProfile", json!({ "client": client })),
                transport::unary::<Value>("account/getBalance", json!({ "client": client })),
            );
            let _ = owner.update(cx, |hero, cx| {
                hero.account.ui.update(cx, |ui, cx| {
                    // `null` means the grant ended during the read; the next state frame says so.
                    if let Ok(value) = &profile
                        && !value.is_null()
                    {
                        ui.apply_profile(profile_query(value), cx);
                    }
                    // Load the picture only when its URL changes; a profile
                    // without one clears it.
                    let source = profile.as_ref().ok().and_then(|value| {
                        value.pointer("/value/avatarUrl")?.as_str().map(str::to_owned)
                    });
                    let ready = profile.as_ref().is_ok_and(|value| {
                        value.get("status").and_then(Value::as_str) == Some("ready")
                    });
                    if ready && source != hero.account.avatar_source {
                        hero.account.avatar_source = source.clone();
                        if source.is_some() {
                            let ui = cx.entity().downgrade();
                            cx.spawn(async move |_, cx| {
                                if let Some(image) = load_avatar().await {
                                    let _ = ui.update(cx, |ui, cx| ui.set_avatar_image(image, cx));
                                }
                            })
                            .detach();
                        } else {
                            ui.clear_avatar(cx);
                        }
                    }
                    if let Ok(value) = &balance
                        && !value.is_null()
                    {
                        ui.apply_balance(balance_query(value), cx);
                    }
                });
            });
        })
        .detach();
    }
}
