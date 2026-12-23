//! The owner's Share management popover. A listing may contact the relay, so
//! it starts only on explicit open, never while rendering a Session header.
use std::{collections::HashSet, rc::Rc, time::Duration};

use dsh_client_ui_primitives::units::u146c::atoms::{ButtonSize, ButtonVariant, button};
use dsh_ui_prelude::{ActiveTheme, locale::Catalog};
use gpui::{App, Context, Div, SharedString, div, prelude::*, px};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{HeaderMenu, Hero};
use crate::transport::{self, UnaryFailure};

#[allow(dead_code)]
#[path = "../../../../../crates/experimental/liveshare/src/units/u049a/locale.rs"]
mod locale;

const BUNDLE: &str = "@deepseek-ai/dsh-experimental-liveshare";
const RECONNECT: &str = "liveshareShares/reconnect";

fn text(cx: &App, name: &str) -> SharedString {
    locale::liveshare_t(cx.global::<Catalog>().locale(), name, &[]).into()
}

pub(super) fn title(cx: &App) -> SharedString {
    text(cx, "manage.title")
}

// Only accept an owner Remote that answered the local offers query. An empty
// list is valid: it restricts plugins, not the owner's ability to reconnect.
async fn offered() -> bool {
    let Ok(inventory) = transport::unary::<Value>("pluginManager/listBundles", json!({})).await
    else {
        return false;
    };
    let Ok(bundles) = dsh_client_ui_plugin_manager::units::u153b::wire::bundles(inventory) else {
        return false;
    };
    if !bundles
        .iter()
        .any(|b| b.installed && b.enabled && b.name == BUNDLE)
    {
        return false;
    }
    transport::unary::<Value>("liveshareShares/capabilities", json!({}))
        .await
        .is_ok_and(|result| result["capabilities"].is_array())
}

/// Do not retain share links, access details, or account data in the view.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Share {
    share_id: String,
    session_title: String,
    online: bool,
    expires_at: Option<String>,
    #[serde(default)]
    reconnect_stopped: bool,
    #[serde(skip)]
    error: Option<&'static str>,
}

#[derive(Deserialize)]
struct Listing {
    shares: Vec<Share>,
}

async fn list() -> Result<Vec<Share>, ()> {
    let result = transport::unary::<Listing>("liveshareShares/list", json!({}))
        .await
        .map_err(|_| ())?;
    let mut distinct = HashSet::new();
    if result
        .shares
        .iter()
        .any(|row| row.share_id.trim().is_empty() || !distinct.insert(&row.share_id))
    {
        return Err(());
    }
    Ok(result.shares)
}

fn now() -> i64 {
    crate::platform::date_now() as i64
}

impl Share {
    fn expires(&self) -> Option<i64> {
        self.expires_at.as_ref().map(|iso| {
            iso.parse::<jiff::Timestamp>()
                .map_or(0, |stamp| stamp.as_millisecond())
        })
    }
    fn eligible(&self, at: i64) -> bool {
        !self.online
            && self.expires().is_none_or(|end| at < end)
            && !matches!(
                self.error,
                Some("viewer.reason.share-not-found" | "viewer.reason.share-expired")
            )
    }
    fn status(&self, at: i64) -> &'static str {
        if self.expires().is_some_and(|end| at >= end) {
            "viewer.reason.share-expired"
        } else if self.online {
            "dialog.share.online"
        } else if self.reconnect_stopped {
            "manage.reconnectStopped"
        } else {
            "dialog.share.offline"
        }
    }
}

fn failure(result: Result<Option<Value>, UnaryFailure>) -> Option<&'static str> {
    let Err(error) = result else { return None };
    let code = match &error {
        UnaryFailure::Remote(value) => value["code"].as_str(),
        _ => None,
    };
    Some(match code {
        Some("liveshareShares/share-not-found") => "viewer.reason.share-not-found",
        Some("liveshareShares/share-expired") => "viewer.reason.share-expired",
        Some("liveshareShares/owner-state-held") => "dialog.ownerStateHeld",
        _ => "manage.reconnectFailed",
    })
}

#[derive(Default)]
pub(in crate::app) struct Shares {
    pub(super) offered: bool,
    pub(super) open: bool,
    loading: bool,
    failed: bool,
    rows: Vec<Share>,
    pending: HashSet<String>,
    expiry: Option<gpui::Task<()>>,
}

impl Shares {
    pub(super) fn close(&mut self) {
        // Pending requests survive a close/reopen; never issue two for one id.
        let pending = std::mem::take(&mut self.pending);
        *self = Self {
            pending,
            ..Default::default()
        };
    }
    fn begin(&mut self, id: &str, at: i64) -> Option<Value> {
        if !self.open
            || !self.offered
            || self.loading
            || self.failed
            || !self
                .rows
                .iter()
                .any(|row| row.share_id == id && row.eligible(at))
            || !self.pending.insert(id.to_owned())
        {
            return None;
        }
        self.rows.iter_mut().find(|s| s.share_id == id)?.error = None;
        Some(json!({"request":{"shareId":id}}))
    }
    fn refreshed(&mut self, id: &str, error: Option<&'static str>, result: Result<Vec<Share>, ()>) {
        let Some(index) = self.rows.iter().position(|row| row.share_id == id) else {
            return;
        };
        match result {
            Ok(rows) => match rows.into_iter().find(|s| s.share_id == id) {
                None => {
                    self.rows.remove(index);
                }
                Some(mut row) => {
                    if !row.online {
                        row.error = error;
                    }
                    self.rows[index] = row;
                }
            },
            Err(()) => {
                self.rows[index].error = error;
                self.failed = true;
            }
        }
    }
}

impl Hero {
    pub(super) fn probe_shares(&mut self, cx: &mut Context<Self>) {
        if self.turn.session.is_none() || self.header_menu != Some(HeaderMenu::More) {
            return;
        }
        let menu = self.header_menu_occurrence;
        cx.spawn(async move |owner, cx| {
            if offered().await {
                let _ = owner.update(cx, |hero, cx| {
                    if hero.header_menu_occurrence == menu
                        && hero.header_menu == Some(HeaderMenu::More)
                    {
                        hero.shares.offered = true;
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    pub(super) fn load_shares(&mut self, cx: &mut Context<Self>) {
        if !self.shares.offered
            || self.shares.loading
            || !self.shares.pending.is_empty() && self.shares.open
        {
            return;
        }
        self.shares.open = true;
        self.shares.loading = true;
        self.shares.expiry = None;
        cx.notify();
        let menu = self.header_menu_occurrence;
        cx.spawn(async move |owner, cx| {
            let result = list().await;
            let _ = owner.update(cx, |hero, cx| {
                if hero.header_menu_occurrence != menu || !hero.shares.open {
                    return;
                }
                hero.shares.loading = false;
                hero.shares.failed = result.is_err();
                if let Ok(rows) = result {
                    hero.shares.rows = rows;
                }
                hero.schedule_share_expiry(cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn schedule_share_expiry(&mut self, cx: &mut Context<Self>) {
        let at = now();
        let next = self
            .shares
            .rows
            .iter()
            .filter_map(Share::expires)
            .filter(|end| *end > at)
            .min();
        self.shares.expiry = next.map(|end| {
            cx.spawn(async move |owner, cx| {
                let wait = (end - at).min(i32::MAX as i64) as u64;
                cx.background_executor()
                    .timer(Duration::from_millis(wait))
                    .await;
                let _ = owner.update(cx, |hero, cx| {
                    hero.schedule_share_expiry(cx);
                    cx.notify();
                });
            })
        });
    }

    fn reconnect_share(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(args) = self.shares.begin(&id, now()) else {
            return;
        };
        let menu = self.header_menu_occurrence;
        cx.notify();
        cx.spawn(async move |owner, cx| {
            let error = failure(transport::unary_result::<Value>(RECONNECT, args).await);
            // Failure can restart automatic retries. Read the actual row rather
            // than turning it online based on a void reply.
            let current = owner
                .update(cx, |hero, cx| {
                    if !hero.shares.open || hero.header_menu_occurrence != menu {
                        hero.shares.pending.remove(&id);
                        if hero.shares.open {
                            hero.shares.failed = true;
                            cx.notify();
                        }
                        return false;
                    }
                    true
                })
                .unwrap_or(false);
            if !current {
                return;
            }
            let result = list().await;
            let _ = owner.update(cx, |hero, cx| {
                hero.shares.pending.remove(&id);
                if !hero.shares.open {
                    return;
                }
                if hero.header_menu_occurrence == menu {
                    hero.shares.refreshed(&id, error, result);
                    hero.schedule_share_expiry(cx);
                } else {
                    hero.shares.failed = true;
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn share_manager(&self, height: f32, cx: &Context<Self>) -> Div {
        let p = cx.theme().palette;
        let at = now();
        let reload = cx.weak_entity();
        let close = cx.weak_entity();
        let mut content = div()
            .id("owner-shares-list")
            .flex()
            .flex_col()
            .min_h_0()
            .overflow_y_scroll()
            .gap(px(10.));
        if self.shares.loading {
            content = content.child(text(cx, "manage.loading"));
        } else {
            if self.shares.failed {
                content = content.child(
                    div()
                        .text_color(p.alias_state_error_primary)
                        .child(text(cx, "manage.unavailable")),
                );
            } else if self.shares.rows.is_empty() {
                content = content.child(text(cx, "manage.empty"));
            }
            for (index, share) in self.shares.rows.iter().enumerate() {
                let mut row = div()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .overflow_hidden()
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .child(share.session_title.clone()),
                    )
                    .child(
                        div()
                            .text_color(p.alias_label_secondary)
                            .child(text(cx, share.status(at))),
                    );
                if let Some(error) = share.error {
                    row = row.child(
                        div()
                            .text_color(p.alias_state_error_primary)
                            .child(text(cx, error)),
                    );
                }
                if share.eligible(at) {
                    let busy = self.shares.pending.contains(&share.share_id);
                    let owner = cx.weak_entity();
                    let id = share.share_id.clone();
                    row = row.child(div().flex().child(button(
                        ("share-reconnect", index),
                        text(
                            cx,
                            if busy {
                                "manage.reconnecting"
                            } else {
                                "manage.reconnect"
                            },
                        ),
                        ButtonVariant::Outline,
                        ButtonSize::Sm,
                        None,
                        busy || self.shares.failed,
                        Some(Rc::new(move |_, cx| {
                            let _ =
                                owner.update(cx, |hero, cx| hero.reconnect_share(id.clone(), cx));
                        })),
                        cx,
                    )));
                }
                content = content.child(row);
            }
        }
        div()
            .flex()
            .flex_col()
            .w_full()
            .max_h(px(height))
            .p(px(10.))
            .gap(px(10.))
            .text_size(px(13.))
            .child(
                div()
                    .flex_none()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(title(cx)),
            )
            .child(content)
            .child(
                div()
                    .flex_none()
                    .flex()
                    .gap(px(6.))
                    .justify_end()
                    .child(button(
                        "shares-refresh",
                        text(cx, "manage.refresh"),
                        ButtonVariant::Ghost,
                        ButtonSize::Sm,
                        None,
                        self.shares.loading || !self.shares.pending.is_empty(),
                        Some(Rc::new(move |_, cx| {
                            let _ = reload.update(cx, |hero, cx| hero.load_shares(cx));
                        })),
                        cx,
                    ))
                    .child(button(
                        "shares-close",
                        text(cx, "manage.done"),
                        ButtonVariant::Primary,
                        ButtonSize::Sm,
                        None,
                        false,
                        Some(Rc::new(move |_, cx| {
                            let _ = close.update(cx, |hero, cx| {
                                hero.set_header_menu(None);
                                cx.notify();
                            });
                        })),
                        cx,
                    )),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn share(id: &str, online: bool) -> Share {
        serde_json::from_value(
            json!({"shareId":id,"sessionTitle":"Team","online":online,"reconnectStopped":true}),
        )
        .unwrap()
    }

    #[test]
    fn reconnect_only_for_offline_live_shares_once() {
        let mut manager = Shares {
            rows: vec![share("online", true), share("paused", false)],
            ..Default::default()
        };
        assert!(manager.begin("paused", 0).is_none());
        manager.offered = true;
        assert!(manager.begin("paused", 0).is_none());
        manager.open = true;
        assert!(manager.begin("online", 0).is_none());
        assert!(manager.begin("not-listed", 0).is_none());
        manager.rows[1].expires_at = Some("invalid".into());
        assert!(manager.begin("paused", 0).is_none());
        manager.rows[1].expires_at = Some("1970-01-01T00:00:01Z".into());
        assert!(manager.begin("paused", 1000).is_none());
        assert_eq!(
            manager.begin("paused", 999),
            Some(json!({"request":{"shareId":"paused"}}))
        );
        assert!(manager.begin("paused", 999).is_none());
        manager.close();
        assert!(!manager.offered && !manager.open && manager.rows.is_empty());
        assert!(manager.pending.contains("paused"));
    }

    #[test]
    fn refusals_and_refresh_are_scoped_to_the_attempted_row() {
        for (code, label, retry) in [
            ("share-not-found", "viewer.reason.share-not-found", false),
            ("share-expired", "viewer.reason.share-expired", false),
            ("owner-state-held", "dialog.ownerStateHeld", true),
            ("other", "manage.reconnectFailed", true),
        ] {
            let error = failure(Err(UnaryFailure::Remote(
                json!({"code":format!("liveshareShares/{code}")}),
            )));
            assert_eq!(error, Some(label));
            let mut manager = Shares {
                rows: vec![share("a", false), share("b", false)],
                ..Default::default()
            };
            manager.refreshed("b", error, Ok(vec![share("a", true), share("b", false)]));
            assert!(!manager.rows[0].online);
            assert_eq!(manager.rows[1].eligible(0), retry);
            manager.refreshed("b", error, Ok(vec![share("b", true)]));
            assert!(manager.rows[1].online && manager.rows[1].error.is_none());
            manager.refreshed("b", error, Ok(vec![]));
            assert_eq!(manager.rows.len(), 1);
        }
        let mut manager = Shares {
            rows: vec![share("a", false)],
            ..Default::default()
        };
        manager.refreshed("a", failure(Ok(None)), Err(()));
        assert!(manager.failed && !manager.rows[0].online);
    }

    #[test]
    fn share_management_copy_has_all_eight_translations() {
        use dsh_ui_prelude::Locale::*;
        for language in [En, Zh, Ja, De, Fr, Es, Ru, Pt] {
            let table = locale::liveshare_table(language);
            for name in [
                "manage.title",
                "manage.refresh",
                "manage.done",
                "manage.empty",
                "manage.loading",
                "manage.unavailable",
                "dialog.share.online",
                "dialog.share.offline",
                "manage.reconnectStopped",
                "manage.reconnect",
                "manage.reconnecting",
                "manage.reconnectFailed",
                "dialog.ownerStateHeld",
                "viewer.reason.share-not-found",
                "viewer.reason.share-expired",
            ] {
                assert!(
                    locale::liveshare_copy(table, name).is_some_and(|s| !s.is_empty()),
                    "{name}"
                );
            }
        }
    }
}
