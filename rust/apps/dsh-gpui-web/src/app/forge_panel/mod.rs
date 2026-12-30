//! The chat header’s forge section and shared session follower.
//!
//! Port of the oracle Session panel's change requests, its environment rows,
//! and the changes view of packages/experimental/client-ui-forge/src/client.
//! Data comes from the Host's forgePanel Remote, which the desktop Host serves
//! from the forge bundle's JS module; the panel shows the oracle's stream and
//! read failure states when the Host does not serve it.

mod archive;
pub(super) use archive::CleanupNotice;
mod copy;
pub(super) mod model;
mod view;

use dsh_experimental_client_ui_forge::units::u044::types::ForgePanelState;
use dsh_ui_prelude::Catalog;
use dsh_ui_prelude::gpui::SharedString;
use gpui::{App, Context, EventEmitter, Instant};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};

use crate::transport::{self, Mux};
use super::live_mark::ChangeMark;

pub(crate) use copy::ForgeCopy;
pub(crate) use model::{ChangeRequest, Scope, Source};
use model::{CommitRange, PanelState};
pub(crate) use model::{EnvironmentRow, session_environment_rows};

/// Bundle whose enabled state shows the panel.
pub(crate) const BUNDLE: &str = "@deepseek-ai/dsh-experimental-forge-bundle";

/// Copy of the panel in the active language.
pub(crate) fn copy(cx: &App) -> ForgeCopy {
    ForgeCopy::new(cx.global::<Catalog>().locale())
}

/// What the panel reports to its host.
#[derive(Clone, Debug)]
pub(crate) enum ForgeEvent {
    /// Turn on the parts of the bundle that are off.
    TurnOn,
    /// Show this notice, with an undo action when it carries one.
    Toast(ForgeToast),
    /// Show the changes of this source.
    Show(Source),
    Prompt,
}

/// One action notice of the panel.
#[derive(Clone, Debug)]
pub(crate) struct ForgeToast {
    pub(crate) text: SharedString,
    pub(crate) success: bool,
    /// Binding URL the notice can add back.
    pub(crate) undo: Option<String>,
}

/// The wire value of the chosen commits, or null for the whole comparison.
pub(super) fn range_value(chosen: Option<&CommitRange>) -> Value {
    match chosen {
        Some(range) => json!({"from": range.from, "to": range.to}),
        None => Value::Null,
    }
}

/// One Session's state on the Host, and the cards of its change requests.
pub(crate) struct ForgePanel {
    pub(crate) session: String,
    /// Latest state the Host streamed.
    pub(crate) state: Option<PanelState>,
    /// The same state in full, for the worktree controls.
    pub(crate) wire: Option<Box<ForgePanelState>>,
    /// Whether the stream ended while the panel still shows it.
    pub(super) disconnected: bool,
    /// Bumped per opened stream, so a replaced stream's frames are dropped.
    stream: u64,
    restoring: bool,
    /// Whether the checkout is being read again, and whether to read once more
    /// after that: it may have changed after the read began.
    revisiting: bool,
    revisit_again: bool,
    /// Change request cards the user expanded or collapsed itself.
    pub(crate) expanded: std::collections::HashMap<String, bool>,
    /// Whether the section shows every bound change request.
    pub(super) unfolded: bool,
    cards: std::collections::HashMap<String, gpui::Entity<super::review_page::ReviewPage>>,
    pub(super) local_mark: ChangeMark,
    card_marks: std::collections::HashMap<String, CardMarks>,
    _mux: Option<Mux>,
}

#[derive(Default)]
struct CardMarks {
    changes: ChangeMark,
    status: ChangeMark,
}

impl EventEmitter<ForgeEvent> for ForgePanel {}

/// Why one read failed.
#[derive(Clone, Debug)]
pub(crate) struct ReadFailure {
    pub(crate) code: Option<String>,
    pub(crate) message: String,
}

impl ReadFailure {
    fn of(error: transport::UnaryFailure) -> Self {
        match error {
            transport::UnaryFailure::Transport(message) => Self {
                code: None,
                message,
            },
            transport::UnaryFailure::Remote(error) => Self {
                code: error.get("code").and_then(Value::as_str).map(str::to_owned),
                message: error
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or("request failed")
                    .to_owned(),
            },
        }
    }
}

/// Read one forge Remote value.
pub(crate) async fn unary<T: DeserializeOwned>(
    method: &'static str,
    args: Value,
) -> Result<T, ReadFailure> {
    match transport::unary_result::<T>(method, args).await {
        Ok(Some(value)) => Ok(value),
        Ok(None) => Err(ReadFailure {
            code: None,
            message: format!("{method} returned no value"),
        }),
        Err(error) => Err(ReadFailure::of(error)),
    }
}

/// Call one forge Remote method whose answer may be null.
pub(crate) async fn unary_value(method: &'static str, args: Value) -> Result<Value, ReadFailure> {
    transport::unary_result::<Value>(method, args)
        .await
        .map(Option::unwrap_or_default)
        .map_err(ReadFailure::of)
}

/// Call one forge Remote method whose answer the panel does not read.
pub(crate) async fn call(method: &'static str, args: Value) -> Result<(), ReadFailure> {
    transport::unary_result::<Value>(method, args)
        .await
        .map(|_| ())
        .map_err(ReadFailure::of)
}

impl ForgePanel {
    #[cfg(test)]
    pub(super) fn card_for_test(&self, url: &str) -> &gpui::Entity<super::review_page::ReviewPage> {
        &self.cards[url]
    }

    /// Follow the state of one Session.
    pub(crate) fn watch(session: String, cx: &mut Context<Self>) -> Self {
        let mut panel = Self {
            session,
            state: None,
            wire: None,
            disconnected: false,
            stream: 0,
            restoring: false,
            revisiting: false,
            revisit_again: false,
            expanded: std::collections::HashMap::new(),
            unfolded: false,
            cards: Default::default(),
            local_mark: ChangeMark::default(),
            card_marks: Default::default(),
            _mux: None,
        };
        if !panel.session.is_empty() {
            panel.follow(cx);
        }
        panel
    }

    fn set_state(&mut self, state: PanelState) {
        let now = Instant::now();
        let local = |state: &PanelState| state.local.as_ref().map(model::LocalChanges::counts);
        self.local_mark.compare(self.state.as_ref().and_then(local), local(&state), now);
        self.card_marks.retain(|url, _| state.change_requests.iter().any(|entry| &entry.url == url));
        if let Some(previous) = &self.state {
            for entry in &state.change_requests {
                let Some(old) = previous.change_requests.iter().find(|old| old.url == entry.url) else {
                    continue;
                };
                let marks = self.card_marks.entry(entry.url.clone()).or_default();
                let counts = |entry: &ChangeRequest| entry.snapshot.as_ref().map(|s| (s.additions, s.deletions));
                let status = |entry: &ChangeRequest| entry.snapshot.as_ref().map(|s| (s.state, s.draft));
                marks.changes.compare(counts(old), counts(entry), now);
                marks.status.compare(status(old), status(entry), now);
            }
        }
        self.state = Some(state);
    }

    /// Follow the Session's panel state.
    pub(super) fn follow(&mut self, cx: &mut Context<Self>) {
        self.stream += 1;
        let stream = self.stream;
        self.disconnected = false;
        let owner = cx.weak_entity();
        let failed = owner.clone();
        let items = cx.to_async();
        let errors = items.clone();
        let session = self.session.clone();
        let mux = Mux::open(
            &[("forgePanel/follow", json!({"sessionId": session}))],
            move |_, value| {
                let wire = ForgePanelState::deserialize(&value)
                    .map_err(|error| log::warn!("forgePanel/follow state: {error}"))
                    .ok()
                    .map(Box::new);
                let Ok(state) = serde_json::from_value::<PanelState>(value) else {
                    log::warn!("forgePanel/follow sent a state this client cannot read");
                    return;
                };
                let _ = owner.update(&mut items.clone(), |panel, cx| {
                    if panel.stream != stream || panel.disconnected {
                        return;
                    }
                    panel.cards.retain(|url, _| {
                        state.change_requests.iter().any(|entry| &entry.url == url)
                    });
                    panel.set_state(state);
                    panel.wire = wire;
                    cx.notify();
                });
            },
            move |error| {
                log::warn!("forgePanel/follow failed: {error}");
                let _ = failed.update(&mut errors.clone(), |panel, cx| {
                    if panel.stream != stream || panel.disconnected {
                        return;
                    }
                    panel.disconnected = true;
                    cx.notify();
                });
            },
        );
        self.disconnected = mux.is_err();
        self._mux = mux.ok();
    }

    /// Open the stream again after it ended.
    pub(crate) fn reconnect(&mut self, cx: &mut Context<Self>) {
        if self.disconnected {
            self.follow(cx);
            cx.notify();
        }
    }

    /// Reinspect the checkout and poll the change requests.
    pub(super) fn refresh(&mut self, cx: &mut Context<Self>) {
        let session = self.session.clone();
        cx.spawn(async move |this, cx| {
            let result = call("forgePanel/refresh", json!({"sessionId": session})).await;
            let _ = this.update(cx, |panel, cx| {
                if result.is_err() {
                    panel.report(copy(cx).t("toast.refreshFailed"), false, None, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Ask the window for the changes of one change request.
    pub(super) fn show(&mut self, url: String, cx: &mut Context<Self>) {
        cx.emit(ForgeEvent::Show(Source::Change(url)));
    }

    /// The bound change request of a change source.
    pub(super) fn change_request(&self, source: &Source) -> Option<&model::ChangeRequest> {
        let Source::Change(url) = source else {
            return None;
        };
        self.state
            .as_ref()?
            .change_requests
            .iter()
            .find(|entry| &entry.url == url)
    }

    pub(super) fn dismiss(&mut self, url: String, name: String, cx: &mut Context<Self>) {
        let session = self.session.clone();
        cx.spawn(async move |this, cx| {
            let result = call(
                "forgePanel/dismiss",
                json!({"sessionId": session, "url": url}),
            )
            .await;
            let _ = this.update(cx, |panel, cx| {
                let copy = copy(cx);
                match result {
                    Ok(()) => {
                        panel.report(
                            copy.t_with("toast.removed", &[("name", &name)]),
                            true,
                            Some(url),
                            cx,
                        );
                    }
                    Err(failure) => {
                        log::warn!("forgePanel/dismiss failed: {}", failure.message);
                        panel.report(copy.t("toast.removeFailed"), false, None, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Mark a draft change request ready for review.
    pub(super) fn mark_ready(&mut self, url: String, name: String, cx: &mut Context<Self>) {
        let session = self.session.clone();
        cx.spawn(async move |this, cx| {
            let result = call(
                "forgePanel/markReady",
                json!({"sessionId": session, "url": url}),
            )
            .await;
            let _ = this.update(cx, |panel, cx| {
                let copy = copy(cx);
                match result {
                    Ok(()) => panel.report(
                        copy.t_with("toast.markedReady", &[("name", &name)]),
                        true,
                        None,
                        cx,
                    ),
                    Err(failure) => {
                        log::warn!("forgePanel/markReady failed: {}", failure.message);
                        panel.report(copy.t("toast.markReadyFailed"), false, None, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn revisit(&mut self, cx: &mut Context<Self>) {
        self.read_checkout(true, cx);
    }

    /// Read the checkout again; `say` shows a failure to the person.
    fn read_checkout(&mut self, say: bool, cx: &mut Context<Self>) {
        if self.revisiting {
            self.revisit_again = true;
            return;
        }
        self.revisiting = true;
        let args = json!({"sessionId":self.session});
        cx.spawn(async move |this, cx| {
            let result = call("forgePanel/revisit", args).await;
            let _ = this.update(cx, |panel, cx| {
                panel.revisiting = false;
                if std::mem::take(&mut panel.revisit_again) {
                    panel.read_checkout(say, cx);
                }
                match result {
                    Err(failure) if say => panel.report(
                        copy(cx).t_with("toast.refreshFailed", &[("message", &failure.message)]),
                        false,
                        None,
                        cx,
                    ),
                    Err(failure) => log::warn!("forgePanel/revisit failed: {}", failure.message),
                    Ok(_) => {}
                }
            });
        })
        .detach();
    }

    pub(super) fn local_action(&self, create: bool, cx: &mut Context<Self>) {
        let Some(state) = self.state.as_ref() else {
            return;
        };
        if !model::has_local_row(state) {
            return;
        }
        if create {
            if model::can_create(state) {
                cx.emit(ForgeEvent::Prompt);
            }
        } else {
            cx.emit(ForgeEvent::Show(Source::Local(Scope::Branch)));
        }
    }

    pub(super) fn restoring(&self) -> bool {
        self.restoring
            || self
                .state
                .as_ref()
                .is_some_and(|s| s.worktree.restoration.is_some())
    }

    /// Check the removed worktree out again.
    pub(crate) fn restore_worktree(&mut self, cx: &mut Context<Self>) {
        if self.restoring()
            || !self.state.as_ref().is_some_and(|state| {
                state.worktree.created.is_some() && state.worktree.missing.is_some()
            })
        {
            return;
        }
        self.restoring = true;
        cx.notify();
        let session = self.session.clone();
        cx.spawn(async move |this, cx| {
            let result = call("forgePanel/restoreWorktree", json!({"sessionId": session})).await;
            let _ = this.update(cx, |panel, cx| {
                panel.restoring = false;
                let copy = copy(cx);
                match result {
                    Ok(()) => panel.report(copy.t("toast.restored"), true, None, cx),
                    Err(failure) => panel.report(
                        copy.t_with("toast.restoreFailed", &[("message", &failure.message)]),
                        false,
                        None,
                        cx,
                    ),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Open a URL in the browser.
    pub(super) fn open_link(&mut self, url: &str) {
        crate::platform::open_url(url);
    }

    /// Show one action notice.
    pub(super) fn report(
        &mut self,
        text: SharedString,
        success: bool,
        undo: Option<String>,
        cx: &mut Context<Self>,
    ) {
        cx.emit(ForgeEvent::Toast(ForgeToast {
            text,
            success,
            undo,
        }));
    }
}

/// Keep the throttle across follower replacement, but only for the last ten seconds.
#[derive(Default)]
pub(super) struct Revisit {
    visible: Option<String>,
    recent: std::collections::HashMap<String, f64>,
}
impl Revisit {
    fn trigger(&mut self, session: Option<&str>, focus: bool, now: f64) -> bool {
        let Some(id) = session.filter(|id| !id.is_empty()) else {
            self.visible = None;
            return false;
        };
        if !focus && self.visible.as_deref() == Some(id) {
            return false;
        }
        self.visible = Some(id.to_owned());
        self.recent.retain(|_, last| now - *last < 10_000.);
        if self.recent.contains_key(id) {
            return false;
        }
        self.recent.insert(id.to_owned(), now);
        true
    }
}
impl super::Hero {
    // Browser GPUI activation follows the IME, not the browser window.
    #[cfg(target_arch = "wasm32")]
    pub(super) fn observe_environment_activation(cx: &mut Context<Self>) {
        let owner = cx.weak_entity();
        let mut app = cx.to_async();
        let watch = crate::platform::watch_page(move |hidden| {
            let _ = owner.update(&mut app, |hero, cx| {
                hero.sidebar_visibility(hidden, cx);
                if !hidden {
                    hero.refresh_account(cx);
                    hero.environment_focus(cx);
                }
            });
        });
        cx.on_release(move |_, _| drop(watch)).detach();
    }

    pub(super) fn environment_visibility(
        &mut self,
        visible: bool,
        focus: bool,
        cx: &mut Context<Self>,
    ) {
        if !focus {
            self.refresh_workspace_environment(visible, false, cx);
        }
        // The first streamed state notifies the shell, completing a deferred show.
        let session = self.session_forge.as_ref().and_then(|entity| {
            let panel = entity.read(cx);
            (visible && panel.state.is_some() && self.turn.session.as_ref() == Some(&panel.session))
                .then_some(panel.session.as_str())
        });
        let dismiss = self.stale_local_menu(session, cx);
        if dismiss { self.object_menu = None; }
        if self
            .forge_revisit
            .trigger(session, focus, crate::platform::date_now())
            && let Some(panel) = &self.session_forge
        {
            panel.update(cx, |panel, cx| panel.revisit(cx));
        }
    }
    pub(super) fn environment_focus(&mut self, cx: &mut Context<Self>) {
        self.check_edited_workspace_folders(cx);
        if self.workspace_environment.visible() {
            self.refresh_workspace_environment(true, true, cx);
        }
        if let Some(plugins) = self.pages.plugins() {
            plugins.update(cx, |page, cx| page.check_forge_hosts(false, cx));
        }
        // The start page names the current branch beside its worktree option,
        // and the branch may have been switched in a terminal meanwhile. A
        // failed read keeps the name and stays quiet: this runs at every focus.
        if self.worktree_option_shown(cx)
            && let Some(panel) = &self.session_forge
        {
            panel.update(cx, |panel, cx| panel.read_checkout(false, cx));
        } else if self.forge_revisit.visible.is_some() {
            self.environment_visibility(true, true, cx);
        }
    }
}
#[cfg(test)]
mod revisit_tests {
    use super::*;
    #[gpui::test]
    fn stream_retry_and_restore_guard(cx: &mut gpui::TestAppContext) {
        use gpui::AppContext as _;
        let panel = cx.new(|cx| ForgePanel::watch(String::new(), cx));
        panel.update(cx, |panel, cx| {
            panel.reconnect(cx);
            assert_eq!(panel.stream, 0, "retry only while disconnected");
            panel.disconnected = true;
            panel.reconnect(cx);
            assert_eq!(panel.stream, 1);
            assert!(
                panel.disconnected,
                "unprepared test transport still offers retry"
            );
            let mut state = PanelState::default();
            state.worktree.restoration = Some(model::Restoration {
                phase: "restoring".to_owned(),
            });
            panel.state = Some(state);
            assert!(panel.restoring());
            panel.restore_worktree(cx);
            assert!(!panel.restoring, "did not dispatch a duplicate restore");
        });
    }

    #[gpui::test]
    fn one_read_of_the_checkout_runs_at_a_time_and_one_follows(cx: &mut gpui::TestAppContext) {
        use gpui::AppContext as _;
        cx.update(|cx| dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En));
        let panel = cx.new(|cx| ForgePanel::watch(String::new(), cx));
        panel.update(cx, |panel, cx| {
            panel.revisit(cx);
            assert!(panel.revisiting && !panel.revisit_again);
            panel.revisit(cx);
            panel.revisit(cx);
            assert!(panel.revisit_again);
        });
    }

    #[test]
    fn revisit_waits_for_state_and_throttles_focus_per_session() {
        let mut gate = Revisit::default();
        assert!(!gate.trigger(None, true, 1.));
        assert!(gate.trigger(Some("a"), false, 10.));
        assert!(gate.trigger(Some("b"), false, 11.));
        assert!(!gate.trigger(Some("a"), false, 12.));
        assert!(!gate.trigger(Some("a"), true, 10_009.));
        assert!(!gate.trigger(Some("a"), false, 10_010.));
        assert!(gate.trigger(Some("a"), true, 10_010.));
        assert!(!gate.trigger(None, false, 20_010.));
        assert!(gate.trigger(Some("a"), false, 20_010.));
    }
}
