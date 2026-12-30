//! Packages that serve worktrees apart from the forge panel: `worktreeUi` answers
//! the calls and streams the request and creation state, which `forgePanel/follow`
//! no longer carries. Older packages have only `forgePanel`.

use dsh_experimental_client_ui_forge::units::u044::types::ForgePanelState;
use gpui::Context;
use serde::Deserialize as _;
use serde_json::{Map, Value, json};

use super::model::PanelState;
use super::{ForgePanel, ReadFailure, call};
use crate::transport::Mux;

const FOLLOW: &str = "worktreeUi/follow";

/// The name a `forgePanel` worktree call has at `worktreeUi`.
pub(in crate::app) fn endpoint(own: bool, panel: &'static str) -> &'static str {
    if !own {
        return panel;
    }
    match panel {
        "forgePanel/revisit" => "worktreeUi/revisit",
        "forgePanel/worktreeBases" => "worktreeUi/worktreeBases",
        "forgePanel/requestWorktree" => "worktreeUi/requestWorktree",
        "forgePanel/cancelWorktree" => "worktreeUi/cancelWorktree",
        "forgePanel/stopCreation" => "worktreeUi/stopCreation",
        "forgePanel/retryWorktree" => "worktreeUi/retryWorktree",
        "forgePanel/restoreWorktree" => "worktreeUi/restoreWorktree",
        "forgePanel/continueInProject" => "worktreeUi/continueInProject",
        "forgePanel/worktreeCleanup" => "worktreeUi/worktreeCleanup",
        other => other,
    }
}

/// Whether the Host has no `worktreeUi`, so the call belongs to `forgePanel`.
pub(in crate::app) fn not_served(failure: &ReadFailure) -> bool {
    matches!(
        failure.code.as_deref(),
        Some("gateway/service-unavailable" | "gateway/method-unavailable")
    )
}

/// The reason of a refusal, under either service's name.
pub(in crate::app) fn refusal(code: Option<&str>) -> Option<&str> {
    let code = code?;
    code.strip_prefix("worktreeUi/")
        .or_else(|| code.strip_prefix("forgePanel/"))
}

/// What a panel keeps of the two streams.
#[derive(Default)]
pub(super) struct Split {
    /// Last state of `forgePanel/follow`.
    panel: Value,
    /// Last state of `worktreeUi/follow`.
    tree: Option<Value>,
    opened: bool,
    mux: Option<Mux>,
}

impl Split {
    /// Open the worktree stream again with the next panel state. Until then the
    /// calls keep going to `worktreeUi`.
    pub(super) fn reopen(&mut self) {
        self.opened = false;
        self.mux = None;
    }
}

/// Whether a `forgePanel/follow` state leaves the worktree to `worktreeUi`.
fn is_split(state: &Value) -> bool {
    state["worktree"].is_object() && state["worktree"].get("editable").is_none()
}

/// The panel state with the worktree facts of `worktreeUi`, in the form the
/// older panel streamed. The option stays hidden until `worktreeUi` has read
/// the checkout.
fn merged(panel: &Value, tree: Option<&Value>) -> Value {
    let served = tree.map(|tree| &tree["worktree"]);
    let mut worktree = Map::new();
    for (name, missing) in [
        ("editable", json!(false)),
        ("blocker", Value::Null),
        ("namePrefix", json!("")),
        ("request", Value::Null),
        ("created", Value::Null),
        ("creation", Value::Null),
        ("failure", Value::Null),
        ("missing", Value::Null),
        ("restoration", Value::Null),
        ("waiting", Value::Null),
    ] {
        let value = served
            .and_then(|served| served.get(name))
            .or_else(|| panel["worktree"].get(name))
            .cloned()
            .unwrap_or(missing);
        worktree.insert(name.to_owned(), value);
    }
    if tree.is_some_and(|tree| tree["checkout"]["state"] != "ready") {
        worktree.insert("editable".to_owned(), json!(false));
    }
    let mut state = panel.clone();
    state["worktree"] = Value::Object(worktree);
    state
}

impl ForgePanel {
    /// Whether this Session's worktree calls go to `worktreeUi`.
    pub(in crate::app) fn worktrees_apart(&self) -> bool {
        self.split.is_some()
    }

    /// Take one state of `forgePanel/follow`.
    pub(super) fn receive(&mut self, value: Value, cx: &mut Context<Self>) {
        if !is_split(&value) {
            self.split = None;
            self.apply(value, cx);
            return;
        }
        let split = self.split.get_or_insert_default();
        split.panel = value;
        let state = merged(&split.panel, split.tree.as_ref());
        let open = !std::mem::replace(&mut split.opened, true);
        self.apply(state, cx);
        if open {
            self.follow_worktree(cx);
        }
    }

    /// Take one state of `worktreeUi/follow`, or none once that stream failed.
    fn receive_worktree(&mut self, tree: Option<Value>, cx: &mut Context<Self>) {
        let Some(split) = self.split.as_mut() else {
            return;
        };
        split.tree = tree;
        if split.panel.is_null() {
            return;
        }
        let state = merged(&split.panel, split.tree.as_ref());
        self.apply(state, cx);
    }

    fn apply(&mut self, value: Value, cx: &mut Context<Self>) {
        let wire = ForgePanelState::deserialize(&value)
            .map_err(|error| log::warn!("forgePanel/follow state: {error}"))
            .ok()
            .map(Box::new);
        let Ok(state) = serde_json::from_value::<PanelState>(value) else {
            log::warn!("forgePanel/follow sent a state this client cannot read");
            return;
        };
        self.cards
            .retain(|url, _| state.change_requests.iter().any(|entry| &entry.url == url));
        self.set_state(state);
        self.wire = wire;
        cx.notify();
    }

    fn follow_worktree(&mut self, cx: &mut Context<Self>) {
        let stream = self.stream;
        let owner = cx.weak_entity();
        let failed = owner.clone();
        let items = cx.to_async();
        let errors = items.clone();
        let mux = Mux::open(
            &[(FOLLOW, json!({"sessionId": self.session}))],
            move |_, value| {
                let _ = owner.update(&mut items.clone(), |panel, cx| {
                    if panel.stream == stream {
                        panel.receive_worktree(Some(value), cx);
                    }
                });
            },
            move |error| {
                log::warn!("{FOLLOW} failed: {error}");
                let _ = failed.update(&mut errors.clone(), |panel, cx| {
                    if panel.stream == stream {
                        panel.receive_worktree(None, cx);
                    }
                });
            },
        );
        if let Some(split) = self.split.as_mut() {
            split.mux = mux.ok();
        }
    }

    /// Have `worktreeUi` read the checkout again, where it streams it.
    pub(super) fn revisit_worktree(&self, cx: &mut Context<Self>) {
        if !self.worktrees_apart() {
            return;
        }
        let args = json!({"sessionId": self.session});
        cx.spawn(async move |_, _| {
            if let Err(failure) = call("worktreeUi/revisit", args).await {
                log::warn!("worktreeUi/revisit failed: {}", failure.message);
            }
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_experimental_client_ui_forge::units::u056b::worktree_toggle::option_of;

    fn panel_state(worktree: Value) -> Value {
        json!({"directory":"/repo","checkout":{"state":"ready",
            "checkout":{"root":"/repo","branch":"main","linked":false,"commit":"abc1234"}},
            "repository":null,"readiness":null,"changeRequests":[],"worktree":worktree,"local":null})
    }

    fn apart() -> Value {
        panel_state(json!({"created":null,"missing":null,"restoration":null}))
    }

    fn tree(checkout: Value) -> Value {
        json!({"directory":"/repo","checkout":checkout,"worktree":{"editable":true,"namePrefix":"dsh-",
            "request":{"from":"refs/heads/main","name":null},"created":null,"creation":null,"failure":null,
            "missing":null,"restoration":null,"waiting":null,"blocker":null}})
    }

    fn ready() -> Value {
        json!({"state":"ready","checkout":{"branch":"main","commit":"abc1234"}})
    }

    #[gpui::test]
    fn the_option_comes_from_the_worktree_stream_of_newer_packages(cx: &mut gpui::TestAppContext) {
        use gpui::AppContext as _;
        let panel = cx.new(|cx| ForgePanel::watch(String::new(), cx));
        panel.update(cx, |panel, cx| {
            panel.receive(apart(), cx);
            assert!(panel.worktrees_apart());
            assert!(
                panel.wire.is_some(),
                "the panel state is read without worktree facts"
            );
            assert!(option_of(panel.wire.as_deref()).is_none());

            panel.receive_worktree(Some(tree(ready())), cx);
            assert_eq!(
                option_of(panel.wire.as_deref()).unwrap().current.as_deref(),
                Some("main")
            );
            assert_eq!(panel.state.as_ref().unwrap().worktree.name_prefix, "dsh-");

            panel.receive(apart(), cx);
            assert!(
                option_of(panel.wire.as_deref()).is_some(),
                "a later panel state keeps the worktree"
            );

            panel.receive_worktree(Some(tree(json!({"state":"failed","message":"no git"}))), cx);
            assert!(option_of(panel.wire.as_deref()).is_none());

            panel.receive_worktree(None, cx);
            assert!(panel.worktrees_apart() && option_of(panel.wire.as_deref()).is_none());
        });
    }

    #[gpui::test]
    fn an_older_panel_state_stays_as_it_is(cx: &mut gpui::TestAppContext) {
        use gpui::AppContext as _;
        let old = panel_state(
            json!({"editable":true,"blocker":null,"namePrefix":"dsh-","request":null,
            "created":null,"creation":null,"failure":null,"missing":null,"restoration":null,"waiting":null}),
        );
        let panel = cx.new(|cx| ForgePanel::watch(String::new(), cx));
        panel.update(cx, |panel, cx| {
            panel.receive(old, cx);
            assert!(!panel.worktrees_apart());
            assert!(option_of(panel.wire.as_deref()).is_some());
        });
    }

    #[test]
    fn calls_and_refusals_under_either_name() {
        for call in [
            "revisit",
            "worktreeBases",
            "requestWorktree",
            "cancelWorktree",
            "stopCreation",
            "retryWorktree",
            "restoreWorktree",
            "continueInProject",
            "worktreeCleanup",
        ] {
            let panel: &'static str = Box::leak(format!("forgePanel/{call}").into_boxed_str());
            assert_eq!(endpoint(false, panel), panel);
            assert_eq!(endpoint(true, panel), format!("worktreeUi/{call}"));
        }
        assert_eq!(
            refusal(Some("worktreeUi/branch-exists")),
            Some("branch-exists")
        );
        assert_eq!(
            refusal(Some("forgePanel/branch-exists")),
            Some("branch-exists")
        );
        assert_eq!(refusal(Some("gateway/internal")), None);
        let failure = |code: &str| ReadFailure {
            code: Some(code.to_owned()),
            message: String::new(),
        };
        assert!(not_served(&failure("gateway/service-unavailable")));
        assert!(!not_served(&failure("worktreeUi/session-busy")));
    }
}
