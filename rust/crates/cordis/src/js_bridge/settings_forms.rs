//! Edits of plugin settings that reach a running plugin without starting it
//! again, and named calls to the worker (`settings_forms.js`).
use super::{JsRowConfigEdit, NodeJsBridge};
use dsh_prelude::serde_json::{Value, json};

impl NodeJsBridge {
    /// Call one of the worker's own named functions. Unlike a callback the
    /// worker handed out, a name outlives a stop: a stopped worker starts.
    pub(super) async fn call_named(&self, name: &str, args: Value) -> Result<Value, String> {
        self.prewarm().await;
        self.call_worker_function(name, vec![args], None).await.map_err(|(message, _)| message)
    }

    pub(super) async fn commit_config(&self, edit: JsRowConfigEdit<'_>) -> bool {
        let answer = self
            .call_named(
                "loader/commitConfig",
                json!({ "id": edit.id, "previous": edit.previous, "config": edit.config, "resolved": edit.resolved }),
            )
            .await;
        let Ok(Value::String(activation)) = answer else { return false };
        // A worker that replaces this one starts the row with the edit.
        let mut idle = self.idle_state();
        idle.row_config.remove(edit.id);
        idle.journal.set_config(&activation, edit.resolved);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::js_bridge::{EvalScope, JsBridge, JsHostServiceHandler, JsPluginSpec};
    use dsh_prelude::{async_trait, tokio};
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex};

    /// A schema as schemastery builds it: `title` and `inner.live` are live
    /// fields, `fixed` is not. Every start is counted.
    const PLUGIN: &str = r#"
const write = Symbol.for('cosmokit.volatile.write');
const live = (value) => { let now = value; return Object.freeze({ get: () => now, [write](next) { now = next; } }); };
const field = (volatile) => ({ type: 'string', meta: { volatile } });
let nodes = 0;
export const Config = {
  type: 'object', meta: {},
  dict: { title: field(true), fixed: field(false), inner: { type: 'object', meta: { default: {} }, dict: { live: field(true) } } },
  toJSON() { const uid = nodes += 2; return { uid, refs: { [uid]: { type: 'object', meta: {}, dict: { title: uid - 1 } }, [uid - 1]: { type: 'string', meta: {} } } }; },
  '~standard': { vendor: 'schemastery', validate: (config) => typeof config.title === 'number'
    ? { issues: [{ message: 'title must be a text' }] }
    : { value: { title: live(config.title), fixed: config.fixed ?? 'f', inner: { live: live(config.inner?.live) } } } },
};
export function apply(ctx, config) {
  const seen = (globalThis.seen ??= []);
  seen.push('start');
  globalThis.read = () => [config.title.get(), config.fixed, config.inner.live.get() ?? null];
  ctx.on('loader/volatile-update', (paths) => { seen.push(paths); });
}
"#;

    /// What rc.4's settings service does, as far as the worker's half reads it.
    const SETTINGS: &str = r#"
export const inject = ['loader'];
export function apply(ctx) {
  let revision = 0;
  const rows = () => [...ctx.loader.entries()].filter((entry) => entry.fiber?.runtime?.Config?.dict);
  const service = {
    asked: 0,
    describe({ redactSecrets } = {}) {
      service.asked += 1;
      if (!redactSecrets) throw new Error('secrets would leave the worker');
      return rows().map((entry) => ({
        ns: entry.options.id, autoGenerate: true, revision, applies: 'live', secrets: [],
        schema: entry.fiber.runtime.Config.toJSON(), value: { title: entry.fiber.effectiveConfig.title.get() },
      }));
    },
    async update(ns, patch, expected) {
      if (expected !== undefined && expected !== revision) {
        throw Object.assign(new Error('changed'), { code: 'SETTINGS_CONFLICT', expected, actual: revision });
      }
      if (patch.fixed) throw new Error('Config field "fixed" is not volatile');
      revision += 1;
      rows().find((entry) => entry.options.id === ns).fiber.effectiveConfig.title[Symbol.for('cosmokit.volatile.write')](patch.title);
    },
  };
  ctx.provide('settings', service);
}
"#;

    struct Directory(PathBuf);

    impl Drop for Directory {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn fixture(label: &str) -> Directory {
        let directory =
            std::env::temp_dir().join(format!("dsh-plugin-forms-{label}-{}", dsh_prelude::uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(directory.join("plugin.mjs"), PLUGIN).unwrap();
        std::fs::write(directory.join("settings.mjs"), SETTINGS).unwrap();
        Directory(directory)
    }

    fn row(directory: &Path, id: &str, file: &str, config: Value) -> JsPluginSpec {
        JsPluginSpec::new(id, directory.join(file).to_string_lossy().into_owned()).with_config(config)
    }

    async fn eval(bridge: &NodeJsBridge, script: &str) -> Value {
        bridge.eval_expression(script, &EvalScope::default()).await.unwrap().into_json()
    }

    async fn commit(bridge: &NodeJsBridge, previous: Value, config: Value) -> bool {
        let edit = JsRowConfigEdit { id: "plug", previous: &previous, config: &config, resolved: &config };
        bridge.commit_row_config(edit).await
    }

    #[tokio::test]
    async fn an_edit_of_live_fields_reaches_the_running_plugin_and_the_next_worker() {
        let directory = fixture("commit");
        let bridge = NodeJsBridge::default();
        let first = json!({ "title": "a", "fixed": "x", "inner": { "live": "l" } });
        let plugin = bridge
            .activate_plugin(&row(&directory.0, "plug", "plugin.mjs", first.clone()), &EvalScope::default())
            .await
            .unwrap();

        let second = json!({ "title": "b", "fixed": "x" });
        assert!(commit(&bridge, first, second.clone()).await);
        assert_eq!(eval(&bridge, "globalThis.read()").await, json!(["b", "x", null]));
        assert_eq!(eval(&bridge, "globalThis.seen").await, json!(["start", [["title"], ["inner", "live"]]]));

        // A field that is not live needs a new start, and nothing changes before it.
        assert!(!commit(&bridge, second.clone(), json!({ "title": "c", "fixed": "y" })).await);
        // As in rc.4, a config the schema refuses leaves the running values.
        assert!(commit(&bridge, second.clone(), json!({ "title": 7, "fixed": "x" })).await);
        assert_eq!(eval(&bridge, "globalThis.read()").await, json!(["b", "x", null]));

        assert!(commit(&bridge, second.clone(), second.clone()).await);
        bridge.suspend_if_idle(&|_| Ok(())).await.expect("the worker stops");
        assert_eq!(eval(&bridge, "globalThis.read()").await, json!(["b", "x", null]));

        // The edit belongs to that start of the row, not to a later one.
        bridge.dispose_plugin(&plugin.activation_id).await.unwrap();
        let third = json!({ "title": "d", "fixed": "z" });
        bridge
            .activate_plugin(&row(&directory.0, "plug", "plugin.mjs", third), &EvalScope::default())
            .await
            .unwrap();
        assert_eq!(eval(&bridge, "globalThis.read()").await, json!(["d", "z", null]));
        bridge.shutdown().await.unwrap();
    }

    #[derive(Default)]
    struct Host(Mutex<Vec<Value>>);

    #[async_trait]
    impl JsHostServiceHandler for Host {
        async fn call(&self, service: &str, params: Value) -> Result<Option<Value>, String> {
            Ok(match service {
                "settings/pluginForms" => {
                    self.0.lock().unwrap().push(params);
                    Some(Value::Null)
                }
                "hmr/reconcileProfile" => Some(params),
                _ => None,
            })
        }
    }

    /// The editor asks the Host to reload the profile in every worker, also in
    /// one that replaces another and starts without the profile's row list.
    #[tokio::test]
    async fn the_config_editor_reloads_the_profile_through_the_host() {
        let directory = fixture("editor");
        let package = directory.0.join("node_modules/@deepseek-ai/dsh-config-editor");
        std::fs::create_dir_all(&package).unwrap();
        let source = "export default class ConfigEditor { constructor(ctx) { ctx.provide('configEditor', this); } \
            async reconcile() { throw new Error('no loader tree here'); } }";
        std::fs::write(package.join("index.mjs"), source).unwrap();
        let bridge = NodeJsBridge::default();
        bridge.add_host_service_handler(Arc::new(Host::default()));
        let editor = row(&package, "config-editor", "index.mjs", json!({}));
        bridge.activate_plugin(&editor, &EvalScope::default()).await.unwrap();
        let scope = EvalScope { service_names: vec!["configEditor".to_owned()], ..EvalScope::default() };
        let script = "ctx.configEditor.reconcile([], ['plug']).then(() => 'reloaded', (error) => error.message)";
        assert_eq!(bridge.eval_expression(script, &scope).await.unwrap().into_json(), json!("reloaded"));
        bridge.shutdown().await.unwrap();
    }

    impl Host {
        /// The lists sent so far, each as its `[ns, revision, title]` rows.
        async fn sent(&self) -> Vec<Value> {
            tokio::time::sleep(std::time::Duration::from_millis(150)).await;
            let lists = std::mem::take(&mut *self.0.lock().unwrap());
            let row = |form: &Value| json!([form["ns"], form["revision"], form["value"]["title"]]);
            lists.iter().map(|list| list["forms"].as_array().unwrap().iter().map(row).collect()).collect()
        }
    }

    async fn settle(bridge: &NodeJsBridge, rows: &[(&str, &str)]) {
        let rows: Vec<Value> = rows
            .iter()
            .map(|(id, name)| json!({ "id": id, "patchId": id, "name": name, "disabled": false, "fiberState": "active" }))
            .collect();
        bridge.push_event("loader/entries", json!({ "entries": rows, "reloaded": true })).await;
    }

    #[tokio::test]
    async fn the_host_is_sent_the_forms_of_third_party_plugins_and_edits_them() {
        let directory = fixture("list");
        let bridge = NodeJsBridge::default();
        let host = Arc::new(Host::default());
        bridge.add_host_service_handler(host.clone());
        let scope = EvalScope::default();
        let with_loader = EvalScope::new().with_service("loader", json!({ "entries": [] }));
        bridge.activate_plugin(&row(&directory.0, "settings", "settings.mjs", json!({})), &with_loader).await.unwrap();
        // DSH's own rows have their forms in the Host, so nothing is asked.
        bridge.activate_plugin(&row(&directory.0, "own", "plugin.mjs", json!({ "title": "o" })), &scope).await.unwrap();
        settle(&bridge, &[("settings", "@deepseek-ai/dsh-settings"), ("own", "@deepseek-ai/dsh-own")]).await;
        assert_eq!(host.sent().await, Vec::<Value>::new());
        let settings = EvalScope { service_names: vec!["settings".to_owned()], ..EvalScope::default() };
        let asked = bridge.eval_expression("ctx.settings.asked", &settings).await.unwrap().into_json();
        assert_eq!(asked, json!(0), "a profile without such a plugin does no work");

        bridge.activate_plugin(&row(&directory.0, "plug", "plugin.mjs", json!({ "title": "p" })), &scope).await.unwrap();
        let rows =
            [("settings", "@deepseek-ai/dsh-settings"), ("own", "@deepseek-ai/dsh-own"), ("plug", "third-party")];
        settle(&bridge, &rows).await;
        assert_eq!(host.sent().await, [json!([["plug", 0, "p"]])]);
        settle(&bridge, &rows).await;
        assert_eq!(host.sent().await, Vec::<Value>::new(), "nothing changed");

        let list = bridge.call_worker_by_name("settings/pluginForms", Value::Null).await.unwrap();
        let write = |run: &Value, input: Value, expected: Value| {
            let request = json!({ "run": run, "method": "update", "ns": "plug", "input": input, "expected": expected });
            bridge.call_worker_by_name("settings/writePluginForm", request)
        };
        // Another worker's revision counts for nothing here.
        let answer = write(&json!("before"), json!({ "title": "q" }), json!(0)).await.unwrap();
        assert_eq!((&answer["again"], &answer["run"]), (&json!(true), &list["run"]));
        let answer = write(&list["run"], json!({ "title": "q" }), json!(0)).await.unwrap();
        assert_eq!((&answer["forms"][0]["value"], &answer["forms"][0]["revision"]), (&json!({ "title": "q" }), &json!(1)));
        assert_eq!(answer["forms"][0]["shape"], list["forms"][0]["shape"], "the same schema, numbered anew");
        let answer = write(&list["run"], json!({ "title": "r" }), json!(0)).await.unwrap();
        assert_eq!(answer, json!({ "error": "changed", "expected": 0, "actual": 1 }));
        let answer = write(&list["run"], json!({ "fixed": "r" }), Value::Null).await.unwrap();
        assert_eq!(answer, json!({ "error": "Config field \"fixed\" is not volatile" }));

        // rc.4's MCP servers run in the worker, so their form comes from here too.
        settle(&bridge, &[rows[0], ("own", "@deepseek-ai/dsh-mcp-manager"), rows[2]]).await;
        assert_eq!(host.sent().await, [json!([["own", 1, "o"], ["plug", 1, "q"]])]);

        // A row that is gone has no form.
        settle(&bridge, &rows[..2]).await;
        assert_eq!(host.sent().await, [json!([])]);
        // A Host that starts to follow is sent the list as it is.
        settle(&bridge, &rows).await;
        host.sent().await;
        bridge.push_event("settings/followForms", Value::Null).await;
        assert_eq!(host.sent().await.len(), 1);
        // These run in the worker too, so their forms come from here.
        let mut running = rows.to_vec();
        for (id, name) in [
            ("timeline-experimental", "@deepseek-ai/dsh-timeline"),
            ("cot-translation", "@deepseek-ai/dsh-experimental-client-ui-cot-translation"),
            ("experimental-inspector", "@deepseek-ai/dsh-experimental-inspector"),
        ] {
            bridge.activate_plugin(&row(&directory.0, id, "plugin.mjs", json!({ "title": "t" })), &scope).await.unwrap();
            running.push((id, name));
            settle(&bridge, &running).await;
            let sent = host.sent().await;
            let forms = sent.last().and_then(Value::as_array).expect("a new list of forms");
            assert!(forms.iter().any(|form| form[0] == id), "{id}: {forms:?}");
        }
        bridge.shutdown().await.unwrap();
    }

    /// A Host with one form of its own, the language.
    struct Language {
        form: Mutex<Option<Value>>,
        asked: Mutex<Vec<Value>>,
    }

    #[async_trait]
    impl JsHostServiceHandler for Language {
        async fn call(&self, service: &str, params: Value) -> Result<Option<Value>, String> {
            let mut form = self.form.lock().unwrap();
            let Some(form) = form.as_mut() else { return Ok(None) };
            match service {
                "settings/writeHostForm" => {
                    self.asked.lock().unwrap().push(params.clone());
                    let revision = form["revision"].clone();
                    if params["expected"].is_u64() && params["expected"] != revision {
                        return Ok(Some(json!({ "error": "changed", "expected": params["expected"], "actual": revision })));
                    }
                    form["value"] = params["input"].clone();
                    form["revision"] = json!(revision.as_u64().unwrap() + 1);
                    Ok(Some(json!({})))
                }
                _ => Ok(None),
            }
        }

        fn call_sync(&self, service: &str, _: &Value) -> Option<Result<Value, String>> {
            let form = self.form.lock().unwrap().clone().filter(|_| service == "settings/hostForms")?;
            self.asked.lock().unwrap().push(json!("read"));
            Some(Ok(json!([form])))
        }
    }

    /// In rc.4 one service knows the settings of all rows. Plugins read the
    /// language from it, so the Host's own forms have to be there too.
    #[tokio::test]
    async fn a_plugin_reads_and_edits_the_settings_of_the_hosts_own_rows() {
        let directory = fixture("host");
        let package = directory.0.join("node_modules/@deepseek-ai/dsh-settings");
        std::fs::create_dir_all(&package).unwrap();
        let source = "export default class SettingsForms { constructor(ctx) { ctx.provide('settings', this); \
            globalThis.told = []; ctx.on('settings/document-updated', (...args) => { told.push(args); }); } \
            describe(options) { return [{ ns: 'plug', value: { title: 'p' }, ...options?.redactSecrets ? { secrets: [] } : {} }]; } \
            async update(ns) { throw new Error(`own ${ns}`); } async replace() {} async mutate() {} }";
        std::fs::write(package.join("index.mjs"), source).unwrap();
        let bridge = NodeJsBridge::default();
        let host = Arc::new(Language { form: Mutex::default(), asked: Mutex::default() });
        bridge.add_host_service_handler(host.clone());
        bridge.activate_plugin(&row(&package, "settings", "index.mjs", json!({})), &EvalScope::default()).await.unwrap();
        let settings = EvalScope { service_names: vec!["settings".to_owned()], ..EvalScope::default() };
        let run = async |script: &str| bridge.eval_expression(script, &settings).await.unwrap().into_json();
        let names = "ctx.settings.describe().map((form) => [form.ns, form.value])";
        let own = json!(["plug", { "title": "p" }]);
        assert_eq!(run(names).await, json!([own]), "a Host that is not up yet has none");

        let form = json!({ "ns": "locale", "revision": 3, "value": { "preference": "en" }, "secrets": [] });
        *host.form.lock().unwrap() = Some(form);
        bridge.push_event("settings/hostForms", Value::Null).await;
        for _ in 0..40 {
            if run("globalThis.told.length").await == json!(1) {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        }
        assert_eq!(run(names).await, json!([own, ["locale", { "preference": "en" }]]));
        assert_eq!(run("globalThis.told").await, json!([["locale", 3]]));
        // As in rc.4, only a redacted list names the secrets.
        let listed = "[undefined, { redactSecrets: true }].map((how) => ctx.settings.describe(how).every((form) => 'secrets' in form))";
        assert_eq!(run(listed).await, json!([false, true]));
        // What a plugin does to its copy stays there.
        run("(ctx.settings.describe()[1].value.preference = 'xx', null)").await;
        assert_eq!(run(names).await[1][1], json!({ "preference": "en" }));
        assert_eq!(*host.asked.lock().unwrap(), [json!("read")], "asked once until something changes");

        let write = |ns: &str, expected: &str| {
            format!(
                "ctx.settings.update('{ns}', {{ preference: 'zh' }}, {expected}).then(() => 'saved', \
                 ({{ name, code, message, expected, actual }}) => ({{ name, code, message, expected, actual }}))"
            )
        };
        assert_eq!(run(&write("locale", "2")).await, json!({
            "name": "SettingsConflictError", "code": "SETTINGS_CONFLICT", "message": "changed", "expected": 2, "actual": 3,
        }));
        assert_eq!(run(&write("locale", "3")).await, json!("saved"));
        assert_eq!(run(names).await[1][1], json!({ "preference": "zh" }));
        assert_eq!(run(&write("plug", "undefined")).await["message"], json!("own plug"));

        host.form.lock().unwrap().as_mut().unwrap()["value"] = json!({ "preference": "fr" });
        bridge.push_event("host/event", json!({ "name": "settings/document-updated", "args": ["locale", 5] })).await;
        assert_eq!(run(names).await[1][1], json!({ "preference": "fr" }), "a change in the Host is seen");
        bridge.shutdown().await.unwrap();
    }
}
