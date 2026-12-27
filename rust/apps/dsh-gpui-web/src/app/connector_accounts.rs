//! rc.4 `connector.account`: the accounts connectors and MCP servers register on
//! the Host, and what only this client knows about them: the operations it
//! started, whose authorization pages open here, and the notices they end in.
//! The watch runs while the Plugins page shows, and after it until the last
//! operation started there has ended.
mod controls;
mod copy;

use super::plugins_page::PluginManagerSurface as Page;
use crate::transport::{self, Mux};
use controls::{Action, ButtonId};
use copy::{LocalizedText, t};
use dsh_ui_prelude::Locale;
use gpui::{AnyElement, App, Context, Window};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    rc::Rc,
    time::Duration,
};

pub(super) const BUNDLE: &str = "@deepseek-ai/dsh-client-ui-connector-account";

// This app does not depend on the registry crate; these mirror its `types.ts`.
#[derive(Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Phase {
    Checking,
    Connecting,
    Connected,
    Disconnected,
    Unavailable,
}
#[derive(Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Variant {
    Primary,
    Ghost,
}
#[derive(Clone, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum Command {
    Start { operation: String },
    Open,
    Cancel,
}
#[derive(Clone, Deserialize, PartialEq, Eq)]
struct Confirmation {
    title: LocalizedText,
    body: LocalizedText,
    label: LocalizedText,
}
#[derive(Clone, Deserialize, PartialEq, Eq)]
struct Button {
    label: LocalizedText,
    command: Command,
    variant: Option<Variant>,
    confirm: Option<Confirmation>,
}
#[derive(Clone, Deserialize, PartialEq, Eq)]
struct Note {
    text: LocalizedText,
    button: Option<Button>,
}
#[derive(Clone, Deserialize, PartialEq, Eq)]
struct Failure {
    text: LocalizedText,
    #[serde(default)]
    details: Vec<String>,
}
#[derive(Clone, Deserialize, PartialEq, Eq)]
struct Display {
    phase: Phase,
    status: LocalizedText,
    badge: Option<LocalizedText>,
    buttons: Vec<Button>,
    connect: Option<Command>,
    detail: Option<LocalizedText>,
    notes: Vec<Note>,
    failure: Option<Failure>,
}
#[derive(Clone, Deserialize, PartialEq, Eq)]
struct Activation {
    title: LocalizedText,
    body: LocalizedText,
    connect: LocalizedText,
}
#[derive(Clone, Deserialize, PartialEq, Eq)]
struct CopyText {
    title: LocalizedText,
    hint: LocalizedText,
    activation: Activation,
}
#[derive(Clone, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct Operation {
    id: String,
    authorization_url: Option<String>,
}
#[derive(Clone, Deserialize, PartialEq, Eq)]
struct Outcome {
    id: String,
    notice: Option<LocalizedText>,
}
#[derive(Clone, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct Entry {
    key: String,
    package_name: Option<String>,
    copy: CopyText,
    display: Display,
    operation: Option<Operation>,
    result: Option<Outcome>,
}
impl Entry {
    fn button(&self, id: ButtonId) -> Option<&Button> {
        match id {
            ButtonId::Main(i) => self.display.buttons.get(i),
            ButtonId::Note(i) => self.display.notes.get(i)?.button.as_ref(),
        }
    }
}
#[derive(Deserialize)]
struct Frame {
    accounts: Vec<Entry>,
}

/// Whether a page may open in the browser: HTTPS, or HTTP on a loopback address
/// such as a local authorization server.
fn allowed(url: &str) -> bool {
    if url.len() > 16384
        || url.contains('\\')
        || url.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return false;
    }
    let Some((scheme, rest)) = url.split_once("://") else {
        return false;
    };
    if !scheme.eq_ignore_ascii_case("https") && !scheme.eq_ignore_ascii_case("http") {
        return false;
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if authority.is_empty() || authority.contains(['@', '%']) {
        return false;
    }
    url::Url::parse(url).is_ok_and(|u| {
        u.username().is_empty()
            && u.password().is_none()
            && u.host_str().is_some()
            && (u.scheme() == "https"
                || (u.scheme() == "http"
                    && matches!(u.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))
                    && ["localhost", "127.0.0.1", "[::1]"].iter().any(|host| {
                        authority
                            .to_ascii_lowercase()
                            .strip_prefix(*host)
                            .is_some_and(|tail| tail.is_empty() || tail.starts_with(':'))
                    })))
    })
}
/// What shows an account: a custom server's page by its account key, a bundle's
/// page, or the prompt after a bundle was switched on.
#[derive(Clone, PartialEq, Eq)]
pub(super) enum Target {
    Server(String),
    Bundle(String),
    Activate(String),
}

/// An operation this client started, with the pages already opened for it.
struct Followed {
    id: String,
    opened: HashSet<String>,
}

/// A confirmation a button asked for.
struct Asking {
    target: Target,
    account: String,
    button: Button,
}

/// The outcome the app reports; no text says that the action did not finish.
pub(super) struct Notice {
    pub(super) text: String,
    pub(super) success: bool,
}

#[derive(Default)]
pub(super) struct Accounts {
    stream: Option<Mux>,
    mounted: bool,
    /// The page is gone; the watch ends with the last followed operation.
    leaving: bool,
    epoch: u64,
    attempts: u32,
    /// Whether the Host stream is delivering; buttons wait while it does not.
    linked: bool,
    rows: Vec<Entry>,
    followed: HashMap<String, Followed>,
    /// Accounts with a call the Host has not answered.
    busy: HashSet<String>,
    asking: Option<Asking>,
}

/// What an arriving list asks of the app.
#[derive(Default)]
struct Arrived {
    open: Vec<String>,
    notices: Vec<LocalizedText>,
}

fn open_page(url: &str, cx: &mut App) {
    if !allowed(url) {
        return;
    }
    #[cfg(not(target_arch = "wasm32"))]
    cx.open_url(url);
    #[cfg(target_arch = "wasm32")]
    {
        let _ = cx;
        if let Some(window) = web_sys::window() {
            let _ =
                window.open_with_url_and_target_and_features(url, "_blank", "noopener,noreferrer");
        }
    }
}

impl Accounts {
    fn unmount(&mut self) {
        *self = Self {
            epoch: self.epoch + 1,
            ..Self::default()
        };
    }

    /// The Plugins page closed. Authorization goes on in the browser, so its
    /// page and its outcome still arrive.
    pub(super) fn leave(&mut self) {
        self.asking = None;
        self.leaving = true;
        self.end_if_done();
    }

    fn end_if_done(&mut self) {
        if self.leaving && self.followed.is_empty() && self.busy.is_empty() {
            self.unmount();
        }
    }

    pub(super) fn sync(&mut self, active: bool, cx: &mut Context<Page>) {
        self.leaving = false;
        if !active {
            // The bundle list may only be loading; a started operation is still followed.
            if self.mounted && self.followed.is_empty() && self.busy.is_empty() {
                self.unmount();
            }
        } else if !self.mounted {
            self.mounted = true;
            self.linked = true;
            self.watch(cx);
        }
    }

    fn watch(&mut self, cx: &mut Context<Page>) {
        let epoch = self.epoch;
        // `Ok` is a list; `Err(true)` a lost connection, which opens again;
        // `Err(false)` a refusal, such as a Host without the registry.
        let receive = || {
            let page = cx.weak_entity();
            let app = cx.to_async();
            move |frame: Result<Value, bool>| {
                let _ = page.update(&mut app.clone(), |page, cx| {
                    if page.accounts.epoch != epoch {
                        return;
                    }
                    match frame.map(serde_json::from_value::<Frame>) {
                        Ok(Ok(frame)) => {
                            let arrived = page.accounts.show(frame.accounts);
                            page.settle_accounts(arrived, cx);
                        }
                        Ok(Err(_)) | Err(false) => page.accounts.linked = false,
                        Err(true) => page.accounts.relink(cx),
                    }
                    cx.notify();
                });
            }
        };
        let (item, refused, failed, end) = (receive(), receive(), receive(), receive());
        self.stream = Mux::open_finite_remote(
            "connectorAccounts/watch",
            json!({}),
            move |value| item(Ok(value)),
            move |_| refused(Err(false)),
            move |_| failed(Err(true)),
            move || end(Err(true)),
        )
        .ok();
        self.linked &= self.stream.is_some();
    }

    /// Keep the accounts with their buttons off, and open the stream again.
    fn relink(&mut self, cx: &mut Context<Page>) {
        self.linked = false;
        self.epoch += 1;
        let epoch = self.epoch;
        let wait = Duration::from_secs(1 << self.attempts.min(4));
        self.attempts += 1;
        cx.spawn(async move |page, cx| {
            cx.background_executor().timer(wait).await;
            let _ = page.update(cx, |page, cx| {
                if page.accounts.epoch == epoch {
                    page.accounts.watch(cx);
                }
            });
        })
        .detach();
    }

    /// Show a list: the accounts it names replace the previous ones, and a
    /// followed operation ends with its result or with its account.
    fn show(&mut self, entries: Vec<Entry>) -> Arrived {
        self.linked = true;
        self.attempts = 0;
        self.rows = entries;
        let rows = &self.rows;
        self.followed
            .retain(|key, _| rows.iter().any(|entry| entry.key == *key));
        self.asking = self
            .asking
            .take()
            .filter(|asking| rows.iter().any(|entry| entry.key == asking.account));
        let mut arrived = Arrived::default();
        for index in 0..self.rows.len() {
            self.track(index, &mut arrived);
        }
        arrived
    }

    /// Open each new page of the account's followed operation once, and report
    /// its success once its result arrives.
    fn track(&mut self, index: usize, arrived: &mut Arrived) {
        let entry = &self.rows[index];
        let Some(followed) = self.followed.get_mut(&entry.key) else {
            return;
        };
        if let Some(operation) = entry.operation.as_ref().filter(|op| op.id == followed.id)
            && let Some(url) = &operation.authorization_url
            && followed.opened.insert(url.clone())
        {
            arrived.open.push(url.clone());
        }
        if let Some(result) = entry
            .result
            .as_ref()
            .filter(|result| result.id == followed.id)
        {
            arrived.notices.extend(result.notice.clone());
            self.followed.remove(&entry.key);
        }
    }

    /// Follow an operation this client started, replacing the account's
    /// previous one. The stream may have delivered it before the call answered.
    fn follow(&mut self, account: &str, id: String) -> Arrived {
        let mut arrived = Arrived::default();
        if let Some(index) = self.rows.iter().position(|entry| entry.key == account) {
            let opened = HashSet::new();
            self.followed
                .insert(account.to_owned(), Followed { id, opened });
            self.track(index, &mut arrived);
        }
        arrived
    }

    fn entry(&self, key: &str) -> Option<&Entry> {
        self.rows.iter().find(|entry| entry.key == key)
    }
    fn package(&self, name: &str) -> Option<&Entry> {
        self.rows
            .iter()
            .find(|entry| entry.package_name.as_deref() == Some(name))
    }
    pub(super) fn activation_done(&self, name: &str) -> bool {
        self.package(name)
            .is_some_and(|e| matches!(e.display.phase, Phase::Connected | Phase::Unavailable))
    }
    pub(super) fn badge(&self, name: &str, locale: Locale, cx: &App) -> Option<AnyElement> {
        controls::badge(self.package(name)?, locale, cx)
    }
    pub(super) fn status(&self, key: &str, locale: Locale, cx: &App) -> Option<AnyElement> {
        Some(controls::status(self.entry(key)?, locale, cx))
    }

    pub(super) fn surfaces(
        &mut self,
        target: Option<Target>,
        locale: Locale,
        window: &mut Window,
        cx: &mut Context<Page>,
    ) -> (Option<AnyElement>, Option<AnyElement>) {
        self.asking = self
            .asking
            .take()
            .filter(|asking| Some(&asking.target) == target.as_ref());
        let Some(target) = target else {
            return (None, None);
        };
        let entry = match &target {
            Target::Server(account) => self.entry(account),
            Target::Bundle(name) | Target::Activate(name) => self.package(name),
        };
        let Some(entry) = entry.cloned().map(Rc::new) else {
            return (None, None);
        };
        let disabled = !self.linked || self.busy.contains(&entry.key);
        let page = cx.weak_entity();
        let shown = entry.clone();
        let subject = target.clone();
        let dispatch: controls::Dispatch = Rc::new(move |action, _, cx| {
            let _ = page.update(cx, |page, cx| {
                page.account_action(&subject, &shown, action, cx);
                cx.notify();
            });
        });
        if matches!(target, Target::Activate(_)) {
            let prompt = controls::activation(&entry, !self.linked, dispatch, locale, window, cx);
            return (None, prompt);
        }
        let section = controls::section(&entry, disabled, dispatch.clone(), locale, cx);
        let modal = self
            .asking
            .as_ref()
            .and_then(|asking| asking.button.confirm.as_ref())
            .and_then(|question| {
                controls::confirm(question, disabled, dispatch, locale, window, cx)
            });
        (Some(section), modal)
    }
}

impl Page {
    fn account_action(
        &mut self,
        target: &Target,
        entry: &Entry,
        action: Action,
        cx: &mut Context<Self>,
    ) {
        let command = match action {
            Action::Click(id) => {
                let Some(button) = entry.button(id).cloned() else {
                    return;
                };
                if button.confirm.is_some() {
                    self.accounts.asking = Some(Asking {
                        target: target.clone(),
                        account: entry.key.clone(),
                        button,
                    });
                    return;
                }
                button.command
            }
            // The dialog closes before its command runs.
            Action::Confirm => match self.accounts.asking.take() {
                Some(asking) => asking.button.command,
                None => return,
            },
            Action::Dismiss if matches!(target, Target::Activate(_)) => {
                return self.finish_account_activation(false, cx);
            }
            Action::Dismiss => {
                self.accounts.asking = None;
                return;
            }
            Action::Connect => {
                self.finish_account_activation(true, cx);
                match entry.display.connect.clone() {
                    Some(command) => command,
                    None => return,
                }
            }
        };
        self.run_account(&entry.key, command, cx);
    }

    fn run_account(&mut self, account: &str, command: Command, cx: &mut Context<Self>) {
        let operation = self
            .accounts
            .entry(account)
            .and_then(|entry| entry.operation.as_ref());
        let (method, args, start) = match command {
            Command::Open => {
                let url = operation.and_then(|operation| operation.authorization_url.clone());
                return url.iter().for_each(|url| open_page(url, cx));
            }
            Command::Cancel => {
                let Some(operation) = operation else {
                    return;
                };
                (
                    "connectorAccounts/cancel",
                    json!({"key":account,"id":operation.id}),
                    false,
                )
            }
            Command::Start { operation } => (
                "connectorAccounts/start",
                json!({"key":account,"operation":operation}),
                true,
            ),
        };
        if !self.accounts.linked || !self.accounts.busy.insert(account.to_owned()) {
            return;
        }
        let account = account.to_owned();
        cx.spawn(async move |page, cx| {
            let result = transport::unary_result::<Value>(method, args).await;
            let _ = page.update(cx, |page, cx| {
                page.accounts.busy.remove(&account);
                let arrived = match result {
                    Ok(Some(Value::String(id))) if start => page.accounts.follow(&account, id),
                    Ok(_) if !start => Arrived::default(),
                    // The Host keeps the diagnostic; this says only to try again.
                    _ => {
                        let text = t(page.account_locale(), "notice.action-failed").to_owned();
                        page.notify_account(
                            Notice {
                                text,
                                success: false,
                            },
                            cx,
                        );
                        Arrived::default()
                    }
                };
                page.settle_accounts(arrived, cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn settle_accounts(&mut self, arrived: Arrived, cx: &mut Context<Self>) {
        for url in &arrived.open {
            open_page(url, cx);
        }
        for text in arrived.notices {
            let text = text.resolve(self.account_locale()).to_owned();
            self.notify_account(
                Notice {
                    text,
                    success: true,
                },
                cx,
            );
        }
        self.accounts.end_if_done();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const ACCOUNT: &str = "mcp:Example";

    fn entry() -> Entry {
        serde_json::from_value(json!({
            "key":ACCOUNT,
            "copy":{"title":{"en":"Account"},"hint":"Fixture","activation":{"title":"Connect","body":"Example","connect":"Connect"}},
            "display":{"status":"Not connected","phase":"disconnected","buttons":[
                {"label":"Connect","command":{"kind":"start","operation":"connect"}}
            ],"notes":[],"failure":{"text":"Cannot connect","details":["EXAMPLE"]}}
        }))
        .unwrap()
    }
    fn waiting(id: &str, url: &str) -> Entry {
        Entry {
            operation: Some(Operation {
                id: id.into(),
                authorization_url: Some(url.into()),
            }),
            ..entry()
        }
    }
    fn ended(id: &str, notice: &str) -> Entry {
        Entry {
            result: Some(Outcome {
                id: id.into(),
                notice: Some(LocalizedText::Plain(notice.into())),
            }),
            ..entry()
        }
    }

    #[test]
    fn the_page_of_an_operation_started_here_opens_once_and_its_result_is_reported_once() {
        let first = "https://example.invalid/one";
        let second = "https://example.invalid/two";
        let mut model = Accounts::default();
        model.show(vec![entry()]);
        assert!(model.follow(ACCOUNT, "mine".into()).open.is_empty());
        assert_eq!(model.show(vec![waiting("mine", first)]).open, [first]);
        assert!(model.show(vec![waiting("mine", first)]).open.is_empty());
        assert_eq!(model.show(vec![waiting("mine", second)]).open, [second]);
        assert_eq!(
            model.show(vec![ended("mine", "Connected")]).notices.len(),
            1
        );
        assert!(
            model
                .show(vec![ended("mine", "Connected")])
                .notices
                .is_empty()
        );
        assert!(model.followed.is_empty());
    }

    #[test]
    fn a_list_that_arrives_before_the_start_answer_still_opens_the_page() {
        let url = "https://example.invalid/authorize";
        let mut model = Accounts::default();
        assert!(model.show(vec![waiting("mine", url)]).open.is_empty());
        assert_eq!(model.follow(ACCOUNT, "mine".into()).open, [url]);
    }

    #[test]
    fn an_operation_of_another_client_neither_opens_nor_reports() {
        let mut model = Accounts::default();
        model.show(vec![entry()]);
        model.follow(ACCOUNT, "mine".into());
        let arrived = model.show(vec![waiting("other", "https://example.invalid/")]);
        assert!(arrived.open.is_empty());
        assert!(model.show(vec![ended("other", "Other")]).notices.is_empty());
        assert!(model.followed.contains_key(ACCOUNT));
        // An account that leaves takes its operation with it.
        model.show(Vec::new());
        assert!(model.followed.is_empty());
    }

    #[test]
    fn the_watch_outlives_the_page_until_the_followed_operation_ends() {
        let mut model = Accounts {
            mounted: true,
            ..Accounts::default()
        };
        model.show(vec![entry()]);
        model.follow(ACCOUNT, "mine".into());
        model.leave();
        assert!(model.mounted && model.linked);
        assert_eq!(
            model.show(vec![ended("mine", "Connected")]).notices.len(),
            1
        );
        model.end_if_done();
        assert!(!model.mounted && model.rows.is_empty());
    }

    #[test]
    fn a_confirmation_stays_while_its_account_changes_and_goes_when_it_leaves() {
        let mut model = Accounts::default();
        model.show(vec![entry()]);
        model.asking = Some(Asking {
            target: Target::Server(ACCOUNT.into()),
            account: ACCOUNT.into(),
            button: entry().display.buttons[0].clone(),
        });
        let mut changed = entry();
        changed.display.buttons.clear();
        model.show(vec![changed]);
        assert!(model.asking.is_some());
        model.show(Vec::new());
        assert!(model.asking.is_none());
    }

    #[test]
    fn a_bundle_reads_the_account_it_owns() {
        let mut owned = entry();
        owned.package_name = Some("bundle".into());
        owned.display.phase = Phase::Connected;
        let mut model = Accounts::default();
        model.show(vec![entry(), owned]);
        assert!(model.activation_done("bundle") && !model.activation_done("Bundle"));
        assert_eq!(
            model
                .entry(ACCOUNT)
                .unwrap()
                .display
                .failure
                .as_ref()
                .unwrap()
                .details,
            ["EXAMPLE"]
        );
    }

    #[test]
    fn account_links_allow_only_https_or_exact_http_loopback() {
        for url in [
            "https://example.invalid/authorize",
            "http://localhost:3434/continue",
            "http://127.0.0.1/",
            "http://[::1]:123/",
        ] {
            assert!(allowed(url));
        }
        for url in [
            "file:///example",
            "javascript:alert(1)",
            "http://example.invalid",
            "http://127.1",
            "http://localhost.example.invalid",
            "https://user@example.invalid",
            "https://localhost\\@example.invalid",
            "https:example.invalid://trusted.invalid",
            "https://a\n.example.invalid",
        ] {
            assert!(!allowed(url));
        }
    }
}
