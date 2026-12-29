//! Preferences that every window of one Host shares, such as the Mac app and
//! its page in a browser.
//!
//! The Host keeps them in the `ui-preferences` settings namespace and tells
//! every client when they change. Each client also keeps a copy in its local
//! storage, which answers reads before the Host does.

use std::cell::RefCell;
use std::collections::BTreeMap;

use gpui::{Context, Window};
use serde_json::{Value, json};

use super::Hero;
use crate::{platform::local_storage, transport};

pub(super) const NAMESPACE: &str = "ui-preferences";

pub(super) const FAVORITE_MODELS: &str = "dsh.model-picker.favorites";
pub(super) const SIDEBAR_VIEW: &str = "dsh.workspace.view.v5";
pub(super) const OPEN_WORKSPACES: &str = "dsh-gpui.workspace.groupExpansion";
pub(super) const DIRECTORY_APP: &str = "dsh.open-in-app.choice";
pub(super) const PLUGIN_REGISTRY: &str = "dsh.pluginManager.registry";
pub(super) const RECENT_TIME_ZONES: &str = "dsh.schedule.recent-time-zones.v1";
pub(super) const FILE_SEARCH: &str = "dsh.sidebar-files.workspace-search.v1";
pub(super) const TERMINAL_SHELL: &str = "dsh.terminal.shell";
pub(super) const CLAUDE_USAGE: &str = "dsh.claude-usage.beside-model";
/// The order the reader gave the Session panel's sections.
pub(super) const SECTION_ORDER: &str =
    dsh_client_ui_session_panel::units::u126b::SECTION_ORDER_STORAGE_KEY;

/// Which interface each plugin gets where that is not left to DSH.
pub(super) const PLUGIN_PAGES: &str = super::plugin_bridge::PLUGIN_CHOICES;

const KEYS: [&str; 11] = [
    FAVORITE_MODELS,
    SIDEBAR_VIEW,
    OPEN_WORKSPACES,
    DIRECTORY_APP,
    PLUGIN_REGISTRY,
    RECENT_TIME_ZONES,
    FILE_SEARCH,
    TERMINAL_SHELL,
    SECTION_ORDER,
    PLUGIN_PAGES,
    CLAUDE_USAGE,
];

/// Set in local storage once this client's own favourites are on the Host.
const JOINED: &str = "dsh.shared-preferences.joined";

#[derive(Default)]
struct Shared {
    /// What this window last read or wrote. Tabs of one browser share their
    /// local storage, so that cannot tell whether a window is up to date.
    known: BTreeMap<&'static str, String>,
    /// Values the Host does not have yet.
    unsent: BTreeMap<&'static str, String>,
    sending: bool,
    /// The Host was read, so nothing of its is overwritten unseen.
    ready: bool,
}

thread_local! {
    static SHARED: RefCell<Shared> = RefCell::default();
}

/// The saved value of `key`, one of this module's constants.
pub(super) fn get(key: &'static str) -> Option<String> {
    let value = local_storage()?.get_item(key).ok().flatten();
    if let Some(value) = &value {
        SHARED.with_borrow_mut(|shared| shared.known.insert(key, value.clone()));
    }
    value
}

/// Save `value` here at once, and on the Host with the next frame.
pub(super) fn set(key: &'static str, value: String) {
    keep(key, &value);
    SHARED.with_borrow_mut(|shared| {
        shared.known.insert(key, value.clone());
        shared.unsent.insert(key, value);
    });
}

/// What waits to go to the Host for `key`.
#[cfg(test)]
pub(super) fn unsent(key: &str) -> Option<String> {
    SHARED.with_borrow(|shared| shared.unsent.get(key).cloned())
}

fn keep(key: &str, value: &str) {
    if let Some(storage) = local_storage()
        && let Err(error) = storage.set_item(key, value)
    {
        log::warn!("preference {key} was not saved: {error:?}");
    }
}

/// `host` with the entries only `own` has behind its own, or `None` if it has
/// all of them.
fn joined_favorites(host: &str, own: &str) -> Option<String> {
    let mut models: Vec<Value> = serde_json::from_str(host).unwrap_or_default();
    let before = models.len();
    for model in serde_json::from_str::<Vec<Value>>(own).unwrap_or_default() {
        if !models.contains(&model) {
            models.push(model);
        }
    }
    (models.len() > before).then(|| Value::Array(models).to_string())
}

impl Shared {
    /// Take over what the Host has. `own` reads this client's saved copy and
    /// `first` is whether it never shared one before. Returns the values that
    /// are new here; the ones the Host lacks become unsent.
    fn adopt(
        &mut self,
        host: &Value,
        first: bool,
        own: impl Fn(&str) -> Option<String>,
    ) -> Vec<(&'static str, String)> {
        self.ready = true;
        let mut changed = Vec::new();
        for key in KEYS {
            if self.unsent.contains_key(key) {
                continue;
            }
            let Some(theirs) = host.get(key).and_then(Value::as_str) else {
                if let Some(own) = own(key) {
                    self.unsent.insert(key, own);
                }
                continue;
            };
            let mut value = theirs.to_owned();
            if first
                && key == FAVORITE_MODELS
                && let Some(joined) = own(key).and_then(|own| joined_favorites(theirs, &own))
            {
                self.unsent.insert(key, joined.clone());
                value = joined;
            }
            if self.known.get(key) != Some(&value) {
                self.known.insert(key, value.clone());
                changed.push((key, value));
            }
        }
        changed
    }

    /// The values to send now, unless a write is under way.
    fn batch(&mut self) -> Option<BTreeMap<&'static str, String>> {
        if !self.ready || self.sending || self.unsent.is_empty() {
            return None;
        }
        self.sending = true;
        Some(self.unsent.clone())
    }

    /// A refused batch waits until the Host is read again.
    fn sent(&mut self, batch: &BTreeMap<&'static str, String>, accepted: bool) {
        self.sending = false;
        if accepted {
            self.unsent.retain(|key, value| batch.get(key) != Some(value));
        } else {
            self.ready = false;
        }
    }
}

impl Hero {
    /// Show what another window saved.
    pub(super) fn adopt_shared_preferences(
        &mut self,
        host: &Value,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(storage) = local_storage() else { return };
        let read = |key: &str| storage.get_item(key).ok().flatten();
        let first = read(JOINED).is_none();
        let changed = SHARED.with_borrow_mut(|shared| shared.adopt(host, first, read));
        if first {
            keep(JOINED, "1");
        }
        for (key, value) in &changed {
            keep(key, value);
            match *key {
                FAVORITE_MODELS => self.reload_favorite_models(window, cx),
                SIDEBAR_VIEW => {
                    self.reload_view_options();
                    self.publish_sessions(window, cx);
                }
                OPEN_WORKSPACES => self.reload_open_workspaces(),
                SECTION_ORDER => self.reload_section_order(),
                CLAUDE_USAGE => {
                    self.claude_usage_mode = super::claude_code::usage::DisplayMode::read(value);
                    self.settings.claude_code.usage.popup = super::codex::quota::Popup::default();
                    self.sync_composer(window, cx);
                }
                PLUGIN_PAGES => cx.defer(super::plugin_bridge::plugin_choices_changed),
                // The others are read when their menu or panel opens.
                _ => {}
            }
        }
        self.send_shared_preferences(window, cx);
        cx.notify();
    }

    /// Send the Host what it does not have yet. Cheap when there is nothing.
    pub(super) fn send_shared_preferences(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(batch) = SHARED.with_borrow_mut(Shared::batch) else { return };
        let ops: Vec<Value> = batch
            .iter()
            .map(|(key, value)| json!({"op": "set", "path": [key], "value": value}))
            .collect();
        cx.spawn_in(window, async move |owner, cx| {
            let result =
                transport::unary::<Value>("settings/mutate", json!({"ns": NAMESPACE, "ops": ops})).await;
            if let Err(error) = &result {
                log::warn!("shared preferences: {error}");
            }
            SHARED.with_borrow_mut(|shared| shared.sent(&batch, result.is_ok()));
            // What was saved meanwhile goes out with the next frame.
            let revision = result.ok().and_then(|view| view.get("revision").and_then(Value::as_u64));
            let _ = owner.update(cx, |hero, cx| {
                if let Some(revision) = revision {
                    hero.settings.revisions.insert(NAMESPACE.to_owned(), revision);
                }
                cx.notify();
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = r#"[["deepseek","v4"]]"#;
    const B: &str = r#"[["openai","gpt"]]"#;

    #[test]
    fn the_first_visit_joins_favourites_and_later_ones_take_the_hosts() {
        let host = json!({FAVORITE_MODELS: A, SIDEBAR_VIEW: "host"});
        let own = |key: &str| match key {
            FAVORITE_MODELS => Some(B.to_owned()),
            SIDEBAR_VIEW => Some("own".to_owned()),
            TERMINAL_SHELL => Some("/bin/zsh".to_owned()),
            _ => None,
        };
        let both = r#"[["deepseek","v4"],["openai","gpt"]]"#.to_owned();
        let mut shared = Shared::default();
        let changed = shared.adopt(&host, true, own);
        assert_eq!(changed, [(FAVORITE_MODELS, both.clone()), (SIDEBAR_VIEW, "host".to_owned())]);
        assert_eq!(
            shared.batch().expect("values the Host lacks"),
            [(FAVORITE_MODELS, both), (TERMINAL_SHELL, "/bin/zsh".to_owned())].into(),
        );
        let changed = Shared::default().adopt(&host, false, own);
        assert_eq!(changed[0], (FAVORITE_MODELS, A.to_owned()));
    }

    #[test]
    fn an_older_answer_does_not_undo_an_unsent_change() {
        let mut shared = Shared::default();
        assert!(shared.batch().is_none());
        shared.adopt(&json!({FAVORITE_MODELS: A}), false, |_| None);
        shared.unsent.insert(FAVORITE_MODELS, B.to_owned());
        let batch = shared.batch().expect("a change to send");
        assert!(shared.batch().is_none(), "one write at a time");
        assert!(shared.adopt(&json!({FAVORITE_MODELS: A}), false, |_| None).is_empty());
        shared.unsent.insert(FAVORITE_MODELS, "[]".to_owned());
        shared.sent(&batch, true);
        assert_eq!(shared.batch().expect("the later change")[FAVORITE_MODELS], "[]");
    }

    #[test]
    fn a_refused_write_waits_for_the_next_read() {
        let mut shared = Shared::default();
        shared.adopt(&json!({}), false, |_| None);
        shared.unsent.insert(FAVORITE_MODELS, B.to_owned());
        let batch = shared.batch().expect("a change to send");
        shared.sent(&batch, false);
        assert!(shared.batch().is_none());
        shared.adopt(&json!({FAVORITE_MODELS: A}), false, |_| None);
        assert_eq!(shared.batch().expect("the same change again"), batch);
    }
}
