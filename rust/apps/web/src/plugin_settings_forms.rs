//! The settings forms of third-party plugins, for the settings page.
//!
//! rc.4's own `settings` service in the plugin worker owns them
//! (`cordis/src/js_bridge/settings_forms.js`). It sends the redacted list
//! whenever it changes; this keeps the last one, so reading it never starts a
//! worker that stopped while idle, and hands edits back to the service.
//!
//! The other way round, plugins read and edit the Host's own forms through
//! that service, as rc.4 has one for all rows.
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use dsh_api_gateway::units::u001::host_events::RemoteEventBroker;
use dsh_api_settings_controller::units::u006b as settings_controller;
use dsh_cordis::js_bridge::{JS_BRIDGE_SERVICE_KEY, JsCompatFacade, JsHostServiceHandler};
use dsh_prelude::async_trait;
use dsh_prelude::serde::Deserialize;
use dsh_prelude::serde_json::{self, Map, Value, json};
use settings_controller::{
    SettingsApplies, SettingsConflictFacts, SettingsDescriptor, SettingsFormsPort, SettingsPathOpView,
    SettingsWriteError,
};

const UPDATED: &str = "settings/document-updated";

/// One list of forms from the worker.
#[derive(Deserialize)]
#[serde(crate = "dsh_prelude::serde")]
struct Update {
    /// Which worker sent it. Each one counts its revisions from 0.
    run: String,
    sequence: u64,
    forms: Vec<Form>,
}

#[derive(Clone, PartialEq, Deserialize)]
#[serde(crate = "dsh_prelude::serde", rename_all = "camelCase")]
struct Form {
    ns: String,
    auto_generate: bool,
    #[serde(default)]
    schema: Value,
    /// The schema without the numbers each description gives its nodes.
    shape: String,
    #[serde(default)]
    value: Value,
    base: Option<Value>,
    user: Option<Value>,
    revision: u64,
    #[serde(default)]
    secrets: Vec<Secret>,
}

#[derive(Clone, PartialEq, Deserialize)]
#[serde(crate = "dsh_prelude::serde")]
struct Secret {
    path: Vec<String>,
    set: bool,
}

impl Form {
    /// Whether a page shows the same for both.
    fn shows(&self, other: &Self) -> bool {
        self.auto_generate == other.auto_generate
            && self.shape == other.shape
            && self.value == other.value
            && self.base == other.base
            && self.user == other.user
            && self.secrets == other.secrets
    }
}

/// A form as the page knows it. A form that went away keeps its place, so its
/// revision never runs backwards.
struct Served {
    form: Option<Form>,
    /// The revision told to the page.
    revision: u64,
}

#[derive(Default)]
struct State {
    run: String,
    sequence: u64,
    served: BTreeMap<String, Served>,
}

impl State {
    /// Take a list and name the forms that changed, with their revisions.
    fn take(&mut self, update: Update) -> Vec<(String, u64)> {
        let same_run = self.run == update.run;
        if same_run && update.sequence <= self.sequence {
            return Vec::new();
        }
        (self.run, self.sequence) = (update.run, update.sequence);
        let mut changed = Vec::new();
        let mut forms: BTreeMap<String, Form> =
            update.forms.into_iter().map(|form| (form.ns.clone(), form)).collect();
        for (ns, served) in &mut self.served {
            let next = forms.remove(ns);
            let changed_now = match (&served.form, &next) {
                // As in rc.4, only an edit or a new page policy is announced: the
                // layers below a row change alone while the profile reloads.
                (Some(before), Some(form)) if same_run => {
                    before.revision != form.revision || before.auto_generate != form.auto_generate
                }
                (Some(before), Some(form)) => !before.shows(form),
                (before, form) => before.is_some() != form.is_some(),
            };
            if changed_now {
                let edited = !same_run
                    || served.form.as_ref().map(|form| form.revision) != next.as_ref().map(|form| form.revision);
                if edited {
                    let told = next.as_ref().map_or(0, |form| form.revision);
                    served.revision = told.max(served.revision + 1);
                }
                changed.push((ns.clone(), served.revision));
            }
            served.form = next;
        }
        for (ns, form) in forms {
            changed.push((ns.clone(), form.revision));
            self.served.insert(ns, Served { revision: form.revision, form: Some(form) });
        }
        changed
    }
}

pub struct PluginSettingsForms {
    services: dsh_cordis::WeakServices,
    state: Mutex<State>,
    events: Mutex<Option<RemoteEventBroker>>,
    host: Mutex<Option<Arc<dyn SettingsFormsPort>>>,
}

/// An edit of one of the Host's own forms by a plugin.
#[derive(Deserialize)]
#[serde(crate = "dsh_prelude::serde")]
struct HostEdit {
    method: String,
    ns: String,
    input: Value,
    expected: Option<u64>,
}

/// What the worker asks and sends on its own.
struct Listener(std::sync::Weak<PluginSettingsForms>);

#[async_trait]
impl JsHostServiceHandler for Listener {
    async fn call(&self, service: &str, params: Value) -> Result<Option<Value>, String> {
        let Some(forms) = self.0.upgrade() else { return Ok(None) };
        match service {
            "settings/pluginForms" => forms.take(params).map(|()| Some(Value::Null)),
            "settings/writeHostForm" => forms.write_host_form(params).await,
            _ => Ok(None),
        }
    }

    // rc.4's `describe` returns the forms at once.
    fn call_sync(&self, service: &str, _: &Value) -> Option<Result<Value, String>> {
        (service == "settings/hostForms").then(|| self.0.upgrade()?.host_forms()).flatten()
    }
}

impl PluginSettingsForms {
    /// Follow the forms of the profile's plugins; `None` without a worker.
    pub async fn follow(services: &dsh_cordis::WeakServices) -> Option<Arc<Self>> {
        let worker = services.get::<JsCompatFacade>(JS_BRIDGE_SERVICE_KEY)?;
        let forms = Arc::new(Self {
            services: services.clone(),
            state: Mutex::default(),
            events: Mutex::default(),
            host: Mutex::default(),
        });
        worker.bridge().add_host_service_handler(Arc::new(Listener(Arc::downgrade(&forms))));
        // The rows may have settled before this could listen. A worker that
        // does not run is not started for it. The worker reads this once it is
        // through with the start of its rows, which the backend does not wait for.
        tokio::spawn(async move { worker.bridge().push_event("settings/followForms", Value::Null).await });
        Some(forms)
    }

    /// Let plugins read and edit the Host's own forms from now on.
    pub fn serve_host(&self, host: Arc<dyn SettingsFormsPort>) {
        *self.host.lock().expect("host forms poisoned") = Some(host);
        let services = self.services.clone();
        tokio::spawn(async move {
            if let Some(worker) = services.get::<JsCompatFacade>(JS_BRIDGE_SERVICE_KEY) {
                worker.bridge().push_event("settings/hostForms", Value::Null).await;
            }
        });
    }

    fn host(&self) -> Option<Arc<dyn SettingsFormsPort>> {
        self.host.lock().expect("host forms poisoned").clone()
    }

    fn host_forms(&self) -> Option<Result<Value, String>> {
        let forms = match self.host()?.describe_redacted() {
            Ok(forms) => forms,
            Err(error) => return Some(Err(error)),
        };
        let forms = forms.into_iter().map(|form| {
            let secrets = form.secrets.unwrap_or_default().into_iter();
            let mut row = json!({
                "ns": form.ns, "autoGenerate": form.auto_generate, "schema": form.schema,
                "revision": form.revision, "applies": form.applies, "value": form.value,
                "secrets": secrets.map(|(path, set)| json!({ "path": path, "set": set })).collect::<Vec<_>>(),
            });
            for (layer, value) in [("base", form.base), ("user", form.user)] {
                if let Some(value) = value {
                    row[layer] = value;
                }
            }
            row
        });
        Some(Ok(forms.collect()))
    }

    async fn write_host_form(&self, params: Value) -> Result<Option<Value>, String> {
        let Some(host) = self.host() else { return Ok(None) };
        let unreadable = |error: serde_json::Error| format!("unreadable settings edit: {error}");
        let HostEdit { method, ns, input, expected } = serde_json::from_value(params).map_err(unreadable)?;
        let done = match method.as_str() {
            "update" => host.update(&ns, serde_json::from_value(input).map_err(unreadable)?, expected).await,
            "replace" => host.replace(&ns, serde_json::from_value(input).map_err(unreadable)?, expected).await,
            "mutate" => host.mutate(&ns, serde_json::from_value(input).map_err(unreadable)?, expected).await,
            _ => return Err(format!("unknown settings edit {method}")),
        };
        Ok(Some(match done {
            Ok(()) => json!({}),
            Err(SettingsWriteError::Rejected(message)) => json!({ "error": message }),
            Err(SettingsWriteError::Conflict(facts)) => {
                json!({ "error": facts.message, "expected": facts.expected, "actual": facts.actual })
            }
        }))
    }

    pub fn set_event_broker(&self, broker: RemoteEventBroker) {
        *self.events.lock().expect("form events poisoned") = Some(broker);
    }

    fn take(&self, list: Value) -> Result<(), String> {
        let update: Update =
            serde_json::from_value(list).map_err(|error| format!("unreadable settings forms: {error}"))?;
        let changed = self.state.lock().expect("forms poisoned").take(update);
        let events = self.events.lock().expect("form events poisoned").clone();
        for (ns, revision) in changed {
            if let Some(events) = &events {
                events.publish_notification(UPDATED, vec![json!(ns), json!(revision)]);
            }
        }
        Ok(())
    }

    async fn call(&self, name: &str, args: Value) -> Result<Value, String> {
        let worker = self
            .services
            .get::<JsCompatFacade>(JS_BRIDGE_SERVICE_KEY)
            .ok_or_else(|| "the plugin worker is not running".to_owned())?;
        worker.bridge().call_worker_by_name(name, args).await
    }

    fn serves(&self, ns: &str) -> bool {
        self.state.lock().expect("forms poisoned").served.get(ns).is_some_and(|served| served.form.is_some())
    }

    fn describe(&self) -> Vec<SettingsDescriptor> {
        let state = self.state.lock().expect("forms poisoned");
        state
            .served
            .values()
            .filter_map(|served| {
                let form = served.form.clone()?;
                Some(SettingsDescriptor {
                    ns: form.ns,
                    auto_generate: form.auto_generate,
                    schema: form.schema,
                    value: form.value,
                    base: form.base,
                    user: form.user,
                    revision: served.revision,
                    applies: SettingsApplies::Live,
                    secrets: Some(form.secrets.into_iter().map(|secret| (secret.path, secret.set)).collect()),
                })
            })
            .collect()
    }

    /// The worker's revision of the form a page read at `expected`.
    fn worker_revision(&self, ns: &str, expected: Option<u64>) -> Result<(String, Option<u64>), SettingsWriteError> {
        let state = self.state.lock().expect("forms poisoned");
        let served = state.served.get(ns);
        let Some((served, form)) = served.and_then(|served| Some((served, served.form.as_ref()?))) else {
            return Err(SettingsWriteError::Rejected(format!("No configurable plugin entry \"{ns}\"")));
        };
        let expected = match expected {
            Some(expected) if expected == served.revision => Some(form.revision),
            Some(expected) => return Err(conflict(ns, expected, served.revision)),
            None => None,
        };
        Ok((state.run.clone(), expected))
    }

    async fn write(
        &self,
        method: &str,
        ns: &str,
        input: Value,
        expected: Option<u64>,
    ) -> Result<(), SettingsWriteError> {
        // A worker that started since sends its list first, once.
        for _ in 0..3 {
            let (run, revision) = self.worker_revision(ns, expected)?;
            let request = json!({ "run": run, "method": method, "ns": ns, "input": input, "expected": revision });
            let answer = self
                .call("settings/writePluginForm", request)
                .await
                .map_err(SettingsWriteError::Rejected)?;
            if let Some(message) = answer["error"].as_str() {
                return Err(match (answer["expected"].as_u64(), expected) {
                    (Some(_), Some(expected)) => {
                        // The page's own number, not the worker's.
                        if let Ok(list) = self.call("settings/pluginForms", Value::Null).await {
                            let _ = self.take(list);
                        }
                        let state = self.state.lock().expect("forms poisoned");
                        conflict(ns, expected, state.served.get(ns).map_or(0, |served| served.revision))
                    }
                    _ => SettingsWriteError::Rejected(message.to_owned()),
                });
            }
            let again = answer["again"] == true;
            self.take(answer).map_err(SettingsWriteError::Rejected)?;
            if !again {
                return Ok(());
            }
        }
        Err(SettingsWriteError::Rejected("the plugin worker keeps restarting".to_owned()))
    }
}

fn conflict(ns: &str, expected: u64, actual: u64) -> SettingsWriteError {
    SettingsWriteError::Conflict(SettingsConflictFacts {
        message: format!(
            "settings namespace \"{ns}\" changed since it was read (expected revision {expected}, now {actual})"
        ),
        expected,
        actual,
    })
}

/// The Host's own forms with those of the plugins. A name the Host serves
/// itself stays the Host's.
pub struct WithPluginForms {
    pub host: Arc<dyn SettingsFormsPort>,
    pub plugins: Arc<PluginSettingsForms>,
}

impl WithPluginForms {
    fn of_plugin(&self, ns: &str) -> bool {
        self.plugins.serves(ns)
            && self.host.describe_redacted().is_ok_and(|rows| rows.iter().all(|row| row.ns != ns))
    }
}

#[async_trait]
impl SettingsFormsPort for WithPluginForms {
    fn writable(&self) -> bool {
        self.host.writable()
    }

    fn describe_redacted(&self) -> Result<Vec<SettingsDescriptor>, String> {
        let mut rows = self.host.describe_redacted()?;
        for form in self.plugins.describe() {
            if rows.iter().all(|row| row.ns != form.ns) {
                rows.push(form);
            }
        }
        rows.sort_by(|left, right| left.ns.cmp(&right.ns));
        Ok(rows)
    }

    async fn update(
        &self,
        ns: &str,
        patch: Map<String, Value>,
        expected_revision: Option<u64>,
    ) -> Result<(), SettingsWriteError> {
        if self.of_plugin(ns) {
            return self.plugins.write("update", ns, Value::Object(patch), expected_revision).await;
        }
        self.host.update(ns, patch, expected_revision).await
    }

    async fn replace(
        &self,
        ns: &str,
        section: Map<String, Value>,
        expected_revision: Option<u64>,
    ) -> Result<(), SettingsWriteError> {
        if self.of_plugin(ns) {
            return self.plugins.write("replace", ns, Value::Object(section), expected_revision).await;
        }
        self.host.replace(ns, section, expected_revision).await
    }

    async fn mutate(
        &self,
        ns: &str,
        ops: Vec<SettingsPathOpView>,
        expected_revision: Option<u64>,
    ) -> Result<(), SettingsWriteError> {
        if self.of_plugin(ns) {
            let ops = serde_json::to_value(ops).map_err(|error| SettingsWriteError::Rejected(error.to_string()))?;
            return self.plugins.write("mutate", ns, ops, expected_revision).await;
        }
        self.host.mutate(ns, ops, expected_revision).await
    }

    async fn prepare_document(&self) -> Result<String, String> {
        self.host.prepare_document().await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_cordis::Runtime;
    use dsh_cordis::js_bridge::{
        EvalScope, EvalValue, JsActivation, JsBridge, JsBridgeError, JsBridgeProvider, JsDisposeReport,
        JsPluginMetadata, JsPluginSpec,
    };

    fn form(ns: &str, revision: u64, title: &str) -> Value {
        json!({
            "ns": ns, "autoGenerate": true, "revision": revision, "applies": "live", "shape": "s",
            "schema": { "uid": 1, "refs": {} }, "value": { "title": title }, "base": {}, "user": { "title": title },
            "secrets": [{ "path": ["token"], "set": true }],
        })
    }

    fn update(run: &str, sequence: u64, forms: Vec<Value>) -> Update {
        serde_json::from_value(json!({ "run": run, "sequence": sequence, "forms": forms })).unwrap()
    }

    fn told(ns: &str, revision: u64) -> Vec<(String, u64)> {
        vec![(ns.to_owned(), revision)]
    }

    #[test]
    fn revisions_never_run_backwards_when_the_worker_starts_again() {
        let mut state = State::default();
        assert_eq!(state.take(update("one", 1, vec![form("plug", 0, "a")])), told("plug", 0));
        assert_eq!(state.take(update("one", 2, vec![form("plug", 3, "b")])), told("plug", 3));
        assert_eq!(state.take(update("one", 1, vec![form("plug", 0, "a")])), [], "an older list comes late");
        // The next worker counts from 0; a page that shows the same is not told.
        assert_eq!(state.take(update("two", 1, vec![form("plug", 0, "b")])), []);
        assert_eq!(state.served["plug"].revision, 3);
        assert_eq!(state.take(update("two", 2, vec![form("plug", 1, "c")])), told("plug", 4));
        // Gone, and back later.
        assert_eq!(state.take(update("two", 3, vec![])), told("plug", 5));
        assert_eq!(state.take(update("two", 4, vec![])), []);
        assert_eq!(state.take(update("two", 5, vec![form("plug", 3, "c")])), told("plug", 6));
    }

    #[test]
    fn a_page_is_told_of_edits_and_page_policies_only() {
        let mut state = State::default();
        state.take(update("one", 1, vec![form("plug", 2, "a")]));
        let mut lower_layer = form("plug", 2, "a");
        lower_layer["base"] = json!({ "title": "bundle" });
        assert_eq!(state.take(update("one", 2, vec![lower_layer.clone()])), []);
        assert_eq!(state.served["plug"].form.as_ref().unwrap().base, Some(json!({ "title": "bundle" })));
        lower_layer["autoGenerate"] = json!(false);
        assert_eq!(state.take(update("one", 3, vec![lower_layer])), told("plug", 2));
    }

    /// A worker that was replaced: its first answer is its list.
    #[derive(Default)]
    struct Worker(Mutex<Vec<Value>>);

    #[async_trait]
    impl JsBridge for Worker {
        fn backend_name(&self) -> &'static str {
            "forms-fixture"
        }
        async fn eval_expression(&self, _: &str, _: &EvalScope) -> Result<EvalValue, JsBridgeError> {
            unreachable!()
        }
        async fn inspect_plugin(&self, _: &str, _: Option<&str>) -> Result<JsPluginMetadata, JsBridgeError> {
            unreachable!()
        }
        async fn activate_plugin(&self, _: &JsPluginSpec, _: &EvalScope) -> Result<JsActivation, JsBridgeError> {
            unreachable!()
        }
        async fn dispose_plugin(&self, _: &str) -> Result<JsDisposeReport, JsBridgeError> {
            unreachable!()
        }
        async fn shutdown(&self) -> Result<(), JsBridgeError> {
            Ok(())
        }
        async fn call_worker_by_name(&self, name: &str, args: Value) -> Result<Value, String> {
            assert_eq!(name, "settings/writePluginForm");
            self.0.lock().unwrap().push(args.clone());
            let list = |revision, title| json!({ "run": "two", "sequence": revision + 1, "forms": [form("plug", revision, title)] });
            if args["run"] != "two" {
                let mut answer = list(0, "a");
                answer["again"] = json!(true);
                return Ok(answer);
            }
            if args["input"]["fixed"].is_string() {
                return Ok(json!({ "error": "Config field \"fixed\" is not volatile" }));
            }
            Ok(list(1, args["input"]["title"].as_str().unwrap()))
        }
    }

    /// The Host's own form of a name a plugin also has.
    struct Host;

    #[async_trait]
    impl SettingsFormsPort for Host {
        fn writable(&self) -> bool {
            true
        }
        fn describe_redacted(&self) -> Result<Vec<SettingsDescriptor>, String> {
            let mut state = State::default();
            state.take(update("host", 1, vec![form("web", 9, "host")]));
            let forms = PluginSettingsForms {
                services: Runtime::new().weak_services(),
                state: Mutex::new(state),
                events: Mutex::default(),
                host: Mutex::default(),
            };
            Ok(forms.describe())
        }
        async fn update(&self, ns: &str, _: Map<String, Value>, _: Option<u64>) -> Result<(), SettingsWriteError> {
            Err(SettingsWriteError::Rejected(format!("host {ns}")))
        }
        async fn replace(&self, _: &str, _: Map<String, Value>, _: Option<u64>) -> Result<(), SettingsWriteError> {
            unreachable!()
        }
        async fn mutate(&self, _: &str, _: Vec<SettingsPathOpView>, _: Option<u64>) -> Result<(), SettingsWriteError> {
            unreachable!()
        }
        async fn prepare_document(&self) -> Result<String, String> {
            unreachable!()
        }
    }

    #[tokio::test]
    async fn an_edit_from_the_page_reaches_the_worker_under_its_own_revision() {
        let worker = Arc::new(Worker::default());
        let mut runtime = Runtime::new();
        runtime.mount(&JsBridgeProvider::new(worker.clone())).await.unwrap();
        let plugins = PluginSettingsForms::follow(&runtime.weak_services()).await.expect("a worker");
        let list = |sequence, forms: Vec<Value>| json!({ "run": "one", "sequence": sequence, "forms": forms });
        plugins.take(list(1, vec![form("plug", 5, "a"), form("web", 1, "plugin")])).unwrap();
        let page = WithPluginForms { host: Arc::new(Host), plugins };
        let shown = || -> Vec<(String, u64, Value)> {
            let rows = page.describe_redacted().unwrap();
            rows.into_iter().map(|row| (row.ns, row.revision, row.value["title"].clone())).collect()
        };
        assert_eq!(shown(), [("plug".into(), 5, json!("a")), ("web".into(), 9, json!("host"))]);

        let patch = |text: Value| text.as_object().unwrap().clone();
        let conflict = page.update("plug", patch(json!({ "title": "b" })), Some(4)).await.unwrap_err();
        assert!(matches!(&conflict, SettingsWriteError::Conflict(facts) if (facts.expected, facts.actual) == (4, 5)));
        assert!(worker.0.lock().unwrap().is_empty(), "a stale edit does not start the worker");

        page.update("plug", patch(json!({ "title": "b" })), Some(5)).await.unwrap();
        let asked: Vec<(Value, Value)> = std::mem::take(&mut *worker.0.lock().unwrap())
            .into_iter()
            .map(|call| (call["run"].clone(), call["expected"].clone()))
            .collect();
        assert_eq!(asked, [(json!("one"), json!(5)), (json!("two"), json!(0))]);
        assert_eq!(shown()[0], ("plug".into(), 6, json!("b")), "the answer already shows the edit");

        let refused = page.update("plug", patch(json!({ "fixed": "x" })), None).await;
        assert_eq!(refused, Err(SettingsWriteError::Rejected("Config field \"fixed\" is not volatile".into())));
        let host = page.update("web", patch(json!({})), None).await;
        assert_eq!(host, Err(SettingsWriteError::Rejected("host web".into())), "the Host keeps its own names");
        let unknown = page.update("other", patch(json!({})), None).await;
        assert_eq!(unknown, Err(SettingsWriteError::Rejected("host other".into())));
        runtime.shutdown().await;
    }

    #[tokio::test]
    async fn a_plugin_reads_and_edits_the_hosts_own_forms() {
        let mut runtime = Runtime::new();
        runtime.mount(&JsBridgeProvider::new(Arc::new(Worker::default()))).await.unwrap();
        let plugins = PluginSettingsForms::follow(&runtime.weak_services()).await.expect("a worker");
        let worker = Listener(Arc::downgrade(&plugins));
        assert!(worker.call_sync("settings/hostForms", &json!({})).is_none(), "no forms before the Host has them");
        plugins.serve_host(Arc::new(Host));
        let forms = worker.call_sync("settings/hostForms", &json!({})).unwrap().unwrap();
        assert_eq!(forms.as_array().unwrap().len(), 1);
        assert_eq!(
            (&forms[0]["ns"], &forms[0]["revision"], &forms[0]["value"]["title"], &forms[0]["applies"]),
            (&json!("web"), &json!(9), &json!("host"), &json!("live"))
        );
        let edit = json!({ "method": "update", "ns": "web", "input": {}, "expected": null });
        assert_eq!(worker.call("settings/writeHostForm", edit).await, Ok(Some(json!({ "error": "host web" }))));
        let unknown = json!({ "method": "delete", "ns": "web", "input": {} });
        assert!(worker.call("settings/writeHostForm", unknown).await.is_err());
        runtime.shutdown().await;
    }
}
