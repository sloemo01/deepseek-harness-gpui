//! One controller per mounted custom section. Rows come only from watchServers;
//! a mutation never predicts a row or stores the submitted form in the controller.
use std::collections::HashMap;

use gpui::{AnyElement, Context, EventEmitter, Task, Window};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{detail::Detail, form::Draft, import::ImportState};
use crate::app::connector_accounts::{Accounts, Target};
use crate::transport::{self, Mux, UnaryFailure};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Status {
    Loading,
    Ready,
    Unavailable,
    Error,
}

#[derive(Clone, Deserialize, PartialEq)]
pub(super) struct Server {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) state: String,
    /// Why a server that is switched on does not run.
    #[serde(default)]
    pub(super) error: String,
    /// The stored entry; the Host leaves it out of a row the form cannot read.
    pub(super) raw: Option<Value>,
    pub(super) inherited: bool,
}

#[derive(Deserialize)]
struct Listing {
    revision: String,
    servers: Vec<Server>,
}

pub(super) enum Failure {
    Conflict,
    Refused(String),
}

#[derive(Clone)]
pub(super) enum Probe {
    Running,
    Passed { tools: usize },
    Failed(String),
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProbeReply {
    ok: bool,
    #[serde(default)]
    tool_names: Vec<String>,
    #[serde(default)]
    message: String,
}

pub(in crate::app) struct Navigate(pub(in crate::app) Option<String>);
impl EventEmitter<Navigate> for Controller {}

#[derive(Default)]
pub(in crate::app) struct Panels {
    pub(super) actions: Option<AnyElement>,
    pub(super) list: Option<AnyElement>,
    pub(super) detail: Option<AnyElement>,
    pub(in crate::app) modal: Option<AnyElement>,
}

pub(in crate::app) struct Controller {
    pub(super) account_section: Option<AnyElement>,
    pub(super) account_statuses: HashMap<String, AnyElement>,
    pub(super) language: String,
    pub(super) status: Status,
    pub(super) servers: Vec<Server>,
    pub(super) failure: Option<Failure>,
    /// Counts the refusals, so that each one is shown for its own time.
    pub(in crate::app) failure_seq: u64,
    pub(super) enabling: Option<(String, bool)>,
    pub(super) attempt: u64,
    pub(super) detail: Option<Detail>,
    pub(super) imports: ImportState,
    pub(super) saving: bool,
    pub(super) probes: HashMap<String, Probe>,
    probe_tasks: HashMap<String, Task<()>>,
    pub(super) revision: String,
    stream: Option<Mux>,
    generation: u64,
    page: Option<String>,
    page_generation: u64,
    /// Whether the page's footer is too narrow for its full labels.
    pub(super) narrow: bool,
    /// Whether the connection test's result is cut short.
    pub(super) clipped: bool,
}

impl Controller {
    pub(super) fn empty(language: &str) -> Self {
        Self {
            account_section: None,
            account_statuses: HashMap::new(),
            language: language.into(),
            status: Status::Loading,
            servers: Vec::new(),
            failure: None,
            failure_seq: 0,
            enabling: None,
            attempt: 0,
            detail: None,
            imports: Default::default(),
            saving: false,
            probes: HashMap::new(),
            probe_tasks: HashMap::new(),
            revision: String::new(),
            stream: None,
            generation: 0,
            page: None,
            page_generation: 0,
            narrow: false,
            clipped: false,
        }
    }

    pub(in crate::app) fn new(language: &str, cx: &mut Context<Self>) -> Self {
        let mut this = Self::empty(language);
        this.follow(cx);
        this
    }

    pub(super) fn navigate(&self, page: Option<String>, cx: &mut Context<Self>) {
        cx.emit(Navigate(page));
    }

    /// Account eligibility belongs to the saved row, never the unsaved form.
    pub(in crate::app) fn account_target(&self, page: &str) -> Option<Target> {
        let id = page.strip_prefix("server:")?;
        let server = self.servers.iter().find(|s| s.id == id)?;
        server.account().map(Target::Server)
    }

    pub(in crate::app) fn account_slots(
        &mut self,
        accounts: &Accounts,
        section: Option<AnyElement>,
        locale: dsh_ui_prelude::Locale,
        cx: &gpui::App,
    ) {
        self.account_section = section;
        self.account_statuses.clear();
        for server in &self.servers {
            if let Some(key) = server.account()
                && let Some(status) = accounts.status(&key, locale, cx)
            {
                self.account_statuses.insert(server.id.clone(), status);
            }
        }
    }

    pub(in crate::app) fn select_page(&mut self, page: Option<&str>) {
        if self.page.as_deref() != page {
            self.page_generation += 1;
            self.page = page.map(str::to_owned);
            self.detail = None;
            self.invalidate_launch();
        }
    }

    pub(in crate::app) fn panels(
        &mut self,
        page: Option<&str>,
        language: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Panels {
        if self.language != language {
            self.language = language.into();
        }
        self.select_page(page);
        let mut panels = Panels::default();
        if self.status == Status::Unavailable {
            return panels;
        }
        let id = page.and_then(|page| page.strip_prefix("server:"));
        if page == Some("new") || id.is_some() {
            panels.detail = Some(self.detail_view(id, window, cx));
            panels.modal = self.detail_modal(window, cx);
        } else {
            panels.actions = Some(self.list_actions(cx));
            panels.list = Some(self.list_view(cx));
            panels.modal = self
                .enable_modal(window, cx)
                .or_else(|| self.import_modal(window, cx));
        }
        panels
    }

    pub(super) fn retry(&mut self, cx: &mut Context<Self>) {
        if self.status == Status::Error {
            self.follow(cx);
            cx.notify();
        }
    }

    pub(super) fn invalidate_launch(&mut self) {
        self.attempt += 1;
        self.enabling = None;
        self.imports.dismiss_risk();
        if let Some(detail) = &mut self.detail {
            detail.dismiss();
        }
    }

    pub(super) fn follow(&mut self, cx: &mut Context<Self>) {
        self.generation += 1;
        let generation = self.generation;
        self.stream = None;
        self.status = Status::Loading;
        let receiver = || {
            let owner = cx.weak_entity();
            let app = cx.to_async();
            move |frame: Result<Value, Option<Value>>| {
                let _ = owner.update(&mut app.clone(), |this, cx| {
                    if this.generation != generation {
                        return;
                    }
                    this.receive(frame);
                    cx.notify();
                });
            }
        };
        let (item, remote, failure, end) = (receiver(), receiver(), receiver(), receiver());
        // Use the structured-error overload: an absent optional service is
        // different from a stream failure, and normal end also needs Retry.
        match Mux::open_finite_remote(
            "connectors/watchServers",
            json!({}),
            move |value| item(Ok(value)),
            move |error| remote(Err(Some(error))),
            move |_| failure(Err(None)),
            move || end(Err(None)),
        ) {
            Ok(stream) => self.stream = Some(stream),
            Err(_) => self.status = Status::Error,
        }
    }

    fn receive(&mut self, frame: Result<Value, Option<Value>>) {
        let absent = match &frame {
            Ok(value) => value["available"] == false,
            Err(Some(error)) => error["code"] == "gateway/service-unavailable",
            Err(None) => false,
        };
        if absent {
            self.status = Status::Unavailable;
            self.imports.invalidate();
            self.servers.clear();
            self.revision.clear();
            self.invalidate_launch();
            self.detail = None;
            self.probes.clear();
            self.probe_tasks.clear();
            self.failure = None;
            return;
        }
        let Some(list) = frame
            .ok()
            .filter(|v| v["available"] == true)
            .and_then(|v| serde_json::from_value::<Listing>(v).ok())
        else {
            // The rows and an open form stay; Retry reads the list again.
            self.status = Status::Error;
            return;
        };
        // A confirmation names the command it starts, so a changed row drops it.
        if let Some((id, _)) = &self.enabling {
            let row = |servers: &[Server]| servers.iter().find(|row| row.id == *id).cloned();
            if row(&self.servers) != row(&list.servers) {
                self.invalidate_launch();
            }
        }
        let same_configuration = |name: &String| {
            let Some(previous) = self.servers.iter().find(|row| row.name == *name) else { return false };
            list.servers.iter().any(|row| {
                row.id == previous.id && row.name == previous.name && row.state == previous.state
                    && row.inherited == previous.inherited && row.raw == previous.raw
            })
        };
        self.probes.retain(|name, _| same_configuration(name));
        self.probe_tasks.retain(|name, _| same_configuration(name));
        self.status = Status::Ready;
        self.revision = list.revision;
        self.servers = list.servers;
    }

    /// Save a new server, or the row `id` names; the list returns once it is stored.
    pub(super) fn save(&mut self, id: Option<String>, draft: Draft, cx: &mut Context<Self>) {
        if self.saving {
            return;
        }
        self.saving = true;
        let args = save_args(id, draft, &self.revision);
        self.change("connectors/saveServer", args, true, cx);
    }

    /// Delete a server. Its page is gone at once; a refusal shows over the list.
    pub(super) fn remove(&mut self, id: String, cx: &mut Context<Self>) {
        let args = json!({"id":id,"revision":self.revision});
        self.change("connectors/removeServer", args, false, cx);
        self.navigate(None, cx);
    }

    pub(super) fn set_enabled(&mut self, id: String, enabled: bool, cx: &mut Context<Self>) {
        let args = json!({"id":id,"enabled":enabled,"revision":self.revision});
        self.change("connectors/setServerEnabled", args, false, cx);
    }

    /// Send one change. The Host sends the list again after it, so nothing is predicted here.
    fn change(&mut self, method: &'static str, args: Value, saves: bool, cx: &mut Context<Self>) {
        self.invalidate_launch();
        self.failure = None;
        let page = self.page_generation;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = transport::unary_result::<Value>(method, args).await;
            let _ = this.update(cx, |this, cx| {
                if saves {
                    this.saving = false;
                }
                match result {
                    Ok(_) if saves && page == this.page_generation => this.navigate(None, cx),
                    Ok(_) => {}
                    Err(error) => {
                        let failure = rejection(error);
                        if matches!(failure, Failure::Conflict) {
                            this.follow(cx);
                        }
                        this.failure = Some(failure);
                        this.failure_seq += 1;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn probe(&mut self, name: String, cx: &mut Context<Self>) {
        self.probes.insert(name.clone(), Probe::Running);
        cx.notify();
        // Replacing the Task cancels the old consumer, even if the Host is still closing its probe.
        self.probe_tasks.insert(
            name.clone(),
            cx.spawn(async move |this, cx| {
                let result =
                    transport::unary_result::<ProbeReply>("mcpManager/probe", json!({"name":name}))
                        .await;
                let _ = this.update(cx, |this, cx| {
                    this.probe_tasks.remove(&name);
                    let probe = match result {
                        Ok(Some(reply)) if reply.ok => Probe::Passed {
                            tools: reply.tool_names.len(),
                        },
                        Ok(reply) => Probe::Failed(reply.unwrap_or_default().message),
                        Err(error) => Probe::Failed(message(&error)),
                    };
                    this.probes.insert(name, probe);
                    cx.notify();
                });
            }),
        );
    }
}

impl Server {
    /// The account key of an OAuth server that runs; the manager holds no other.
    fn account(&self) -> Option<String> {
        (self.state == "on" && self.raw.as_ref()?.get("oauth").is_some())
            .then(|| format!("mcp:{}", self.name))
    }
}

fn save_args(id: Option<String>, draft: Draft, revision: &str) -> Value {
    let mut args = json!({"draft":draft,"revision":revision});
    if let Some(id) = id {
        args["id"] = id.into();
    }
    args
}

/// The reason the Host gave, or why the call did not reach it.
pub(super) fn message(error: &UnaryFailure) -> String {
    match error {
        UnaryFailure::Remote(error) => error["message"].as_str().unwrap_or_default().into(),
        UnaryFailure::Transport(text) => text.clone(),
    }
}

fn rejection(error: UnaryFailure) -> Failure {
    match &error {
        UnaryFailure::Remote(value) if value["code"] == "connectors/conflict" => Failure::Conflict,
        _ => Failure::Refused(message(&error)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Entity, Render, TestAppContext, div, prelude::*};

    fn listing(revision: &str) -> Value {
        json!({"available":true,"revision":revision,"servers":[
            {"id":"one","name":"one","state":"off","inherited":false,
             "raw":{"serverName":"one","transport":"stdio","command":"example"}},
            {"id":"two","name":"two","state":"failed","error":"unavailable","inherited":true}
        ]})
    }

    #[test]
    fn only_a_running_oauth_server_has_an_account() {
        let mut c = Controller::empty("en");
        c.servers.push(Server {
            id: "row".into(),
            name: "Example-Case".into(),
            state: "on".into(),
            error: String::new(),
            raw: Some(json!({"oauth":{}})),
            inherited: true,
        });
        assert!(
            matches!(c.account_target("server:row"),Some(Target::Server(account)) if account=="mcp:Example-Case")
        );
        assert!(c.account_target("new").is_none());
        assert!(c.account_target("server:Example-Case").is_none());
        for state in ["off", "failed"] {
            c.servers[0].state = state.into();
            assert!(c.account_target("server:row").is_none());
        }
        c.servers[0].state = "on".into();
        c.servers[0].raw = Some(json!({"transport":"stdio"}));
        assert!(c.account_target("server:row").is_none());
    }

    #[test]
    fn stream_failure_keeps_rows_but_absence_removes_the_section() {
        let mut c = Controller::empty("en");
        c.receive(Ok(listing("r1")));
        assert_eq!(c.status, Status::Ready);
        assert!(c.servers[0].raw.is_some() && c.servers[1].raw.is_none());
        assert_eq!(c.servers[1].error, "unavailable");
        c.receive(Err(None));
        assert_eq!(c.status, Status::Error);
        assert_eq!(c.servers.len(), 2);
        c.receive(Ok(json!({"available":true})));
        assert_eq!(c.status, Status::Error);
        c.receive(Err(Some(json!({"code":"gateway/service-unavailable"}))));
        assert_eq!(c.status, Status::Unavailable);
        assert!(c.servers.is_empty() && c.revision.is_empty());
        c.receive(Ok(listing("r2")));
        c.receive(Ok(json!({"available":false})));
        assert_eq!(c.status, Status::Unavailable);
    }

    #[test]
    fn a_new_list_keeps_results_and_asks_again_only_for_a_changed_command() {
        let mut c = Controller::empty("en");
        c.receive(Ok(listing("r1")));
        c.enabling = Some(("one".into(), true));
        c.probes.insert("one".into(), Probe::Running);
        c.receive(Err(None));
        c.receive(Ok(listing("r2")));
        assert!(c.enabling.is_some() && c.probes.len() == 1 && c.revision == "r2");
        let mut replaced = listing("r3");
        replaced["servers"][0]["raw"]["command"] = json!("different");
        c.receive(Ok(replaced));
        assert!(c.enabling.is_none());
    }

    #[test]
    fn save_omits_new_id_and_distinguishes_conflict_from_refusal() {
        let new = save_args(None, Draft::default(), "once");
        assert!(new.get("id").is_none());
        assert_eq!(new["revision"], "once");
        let edit = save_args(Some("row".into()), Draft::default(), "twice");
        assert_eq!(edit["id"], "row");
        assert_eq!(edit["revision"], "twice");
        let refusal = |code| {
            rejection(UnaryFailure::Remote(
                json!({"code":code,"message":"declined"}),
            ))
        };
        assert!(matches!(refusal("connectors/conflict"), Failure::Conflict));
        assert!(
            matches!(refusal("connectors/refused"), Failure::Refused(text) if text == "declined")
        );
    }

    #[gpui::test]
    fn a_replaced_connector_has_no_test_result_or_pending_probe(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let controller = cx.new(|_| Controller::empty("en"));
            controller.update(cx, |c, cx| {
                let mut original = listing("r1");
                original["servers"][0]["state"] = json!("on");
                c.receive(Ok(original.clone()));
                c.probes.insert("one".into(), Probe::Passed { tools: 3 });
                let mut replaced = original.clone();
                replaced["revision"] = json!("r2");
                c.receive(Ok(replaced.clone()));
                assert!(matches!(c.probes.get("one"), Some(Probe::Passed { tools: 3 })));
                replaced["revision"] = json!("r3");
                replaced["servers"][0]["raw"]["command"] = json!("replacement");
                c.receive(Ok(replaced.clone()));
                assert!(!c.probes.contains_key("one"), "a same-name replacement has not been tested");

                c.probe("one".into(), cx);
                assert!(c.probe_tasks.contains_key("one"));
                c.receive(Ok(original));
                assert!(!c.probe_tasks.contains_key("one"), "the old request no longer owns the result");
                assert!(!c.probes.contains_key("one"));
            });
        });
    }

    struct Fixture(Entity<Controller>);
    impl Render for Fixture {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let panels = self.0.update(cx, |controller, cx| {
                controller.panels(None, "en", window, cx)
            });
            div()
                .size_full()
                .flex()
                .flex_col()
                .when(panels.actions.is_none() && panels.list.is_none(), |root| {
                    root.debug_selector(|| "custom-unmounted".into())
                })
                .children(panels.actions.map(|actions| {
                    div()
                        .debug_selector(|| "custom-actions".into())
                        .child(actions)
                }))
                .children(
                    panels
                        .list
                        .map(|list| div().debug_selector(|| "custom-section".into()).child(list)),
                )
                .children(panels.modal)
        }
    }

    #[gpui::test]
    fn escape_revokes_local_launch_without_writing(cx: &mut TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::init(
                cx,
                dsh_ui_prelude::Appearance::Dark,
                dsh_ui_prelude::Locale::En,
            )
        });
        let (fixture, cx) = cx.add_window_view(|_, cx| {
            let controller = cx.new(|_| {
                let mut state = Controller::empty("en");
                state.receive(Ok(listing("r1")));
                state.enabling = Some(("one".into(), true));
                state
            });
            cx.observe(&controller, |_, _, cx| cx.notify()).detach();
            Fixture(controller)
        });
        cx.simulate_resize(gpui::size(gpui::px(780.), gpui::px(540.)));
        cx.run_until_parked();
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        fixture.update(cx, |fixture, cx| {
            let state = fixture.0.read(cx);
            assert!(state.enabling.is_none() && !state.saving);
        });
    }

    #[gpui::test]
    fn mounted_section_follows_host_availability(cx: &mut TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::init(
                cx,
                dsh_ui_prelude::Appearance::Light,
                dsh_ui_prelude::Locale::En,
            )
        });
        // Never open a stream or touch the profile in a window test.
        let (fixture, cx) = cx.add_window_view(|_, cx| {
            let controller = cx.new(|_| {
                let mut state = Controller::empty("en");
                state.receive(Ok(json!({"available":true,"revision":"r1","servers":[]})));
                state
            });
            cx.observe(&controller, |_, _, cx| cx.notify()).detach();
            Fixture(controller)
        });
        cx.simulate_resize(gpui::size(gpui::px(780.), gpui::px(480.)));
        cx.run_until_parked();
        assert!(cx.debug_bounds("custom-actions").is_some());
        assert!(cx.debug_bounds("custom-section").is_some());
        fixture.update(cx, |fixture, cx| {
            fixture.0.update(cx, |controller, cx| {
                controller.receive(Ok(json!({"available":false})));
                cx.notify();
            })
        });
        cx.run_until_parked();
        // GPUI reuses frame debug maps. Check for a new positive marker
        // rather than assuming old selectors were removed on the next draw.
        assert!(cx.debug_bounds("custom-unmounted").is_some());
    }
}
