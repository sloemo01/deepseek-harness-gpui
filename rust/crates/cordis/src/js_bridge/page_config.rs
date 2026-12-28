//! Tests of `page_config.js`: the settings a plugin's page part gets.
use super::{EvalScope, JsBridge, JsHostServiceHandler, JsPluginSpec, JsRowConfigEdit, NodeJsBridge};
use dsh_prelude::serde_json::{Value, json};
use dsh_prelude::{async_trait, tokio};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

/// A schema as schemastery builds it. `size` cannot be sent when it is not a
/// number that JSON has.
const PLUGIN: &str = r#"
const write = Symbol.for('cosmokit.volatile.write');
const live = (value) => { let now = value; return Object.freeze({ get: () => now, [write](next) { now = next; } }); };
const text = (meta = {}) => ({ type: 'string', meta });
export const Config = {
  type: 'object', meta: {},
  dict: {
    title: text({ volatile: true }), token: text({ volatile: true, role: 'secret' }), fixed: text(),
    size: { type: 'number', meta: { volatile: true } },
    inner: { type: 'object', meta: { volatile: true }, dict: { open: text(), key: text({ role: 'secret' }) } },
    list: { type: 'array', meta: { volatile: true }, inner: text({ role: 'secret' }) },
  },
  toJSON() { return {}; },
  '~standard': { vendor: 'schemastery', validate: (config) => ({ value: {
    title: live(config.title ?? 'untitled'), token: live(config.token), fixed: config.fixed ?? 'f',
    size: live(config.size === 'none' ? NaN : config.size), inner: live(config.inner ?? {}), list: live(config.list ?? []),
  } }) },
};
export function apply(ctx, config) {
  ctx.on('loader/volatile-update', () => { globalThis.toldAt = config.title.get(); });
}
"#;

#[derive(Default)]
struct Host {
    taken: Mutex<Vec<Value>>,
    closed: AtomicBool,
}

#[async_trait]
impl JsHostServiceHandler for Host {
    async fn call(&self, _: &str, _: Value) -> Result<Option<Value>, String> {
        Ok(None)
    }

    fn call_sync(&self, service: &str, params: &Value) -> Option<Result<Value, String>> {
        (service == "clientModules/config").then(|| {
            if self.closed.load(Ordering::Relaxed) {
                return Err("clientModules is not active".to_owned());
            }
            self.taken.lock().unwrap().push(params.clone());
            Ok(Value::Null)
        })
    }
}

impl Host {
    fn take(&self) -> Vec<Value> {
        std::mem::take(&mut *self.taken.lock().unwrap())
    }
}

struct Directory(PathBuf);

impl Drop for Directory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn plugin() -> (Directory, String) {
    let directory = std::env::temp_dir().join(format!("dsh-page-config-{}", dsh_prelude::uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(directory.join("plugin.mjs"), PLUGIN).unwrap();
    let file = directory.join("plugin.mjs").to_string_lossy().into_owned();
    (Directory(directory), file)
}

fn bridge(host: &Arc<Host>) -> NodeJsBridge {
    let bridge = NodeJsBridge::default();
    bridge.add_host_service_handler(host.clone());
    bridge
}

async fn commit(bridge: &NodeJsBridge, previous: &Value, config: &Value) {
    let edit = JsRowConfigEdit { id: "plug", previous, config, resolved: config };
    assert!(bridge.commit_row_config(edit).await);
}

#[tokio::test]
async fn the_host_has_a_plugins_page_settings_when_it_started_and_after_every_change() {
    let (_directory, file) = plugin();
    let host = Arc::new(Host::default());
    let bridge = bridge(&host);
    let first = json!({
        "title": "a", "token": "secret-1", "fixed": "x", "size": 3,
        "inner": { "open": "o", "key": "secret-2" }, "list": ["secret-3"],
    });
    let spec = JsPluginSpec::new("plug", file.clone()).with_config(first.clone());
    bridge.activate_plugin(&spec, &EvalScope::default()).await.unwrap();
    // Live fields only, without their secrets; `fixed` is not live.
    let expected = json!({ "title": "a", "size": 3, "inner": { "open": "o" }, "list": [] });
    let defaults = json!({ "title": "untitled", "inner": {}, "list": [] });
    assert_eq!(host.take(), [json!({ "name": file, "config": expected, "defaults": defaults })]);

    let mut second = first.clone();
    second["title"] = json!("b");
    commit(&bridge, &first, &second).await;
    let sent = host.take();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0]["config"]["title"], "b");
    let told = bridge.eval_expression("globalThis.toldAt", &EvalScope::default()).await.unwrap().into_json();
    assert_eq!(told, "b");

    // A value JSON does not have leaves the last ones in place.
    let mut third = second.clone();
    third["size"] = json!("none");
    commit(&bridge, &second, &third).await;
    assert_eq!(host.take(), Vec::<Value>::new());
    bridge.shutdown().await.unwrap();
}

/// A profile may start its page service after a plugin.
#[tokio::test]
async fn settings_the_host_could_not_take_are_sent_once_the_rows_settled() {
    let (_directory, file) = plugin();
    let host = Arc::new(Host::default());
    host.closed.store(true, Ordering::Relaxed);
    let bridge = bridge(&host);
    let spec = JsPluginSpec::new("plug", file.clone()).with_config(json!({ "title": "a" }));
    bridge.activate_plugin(&spec, &EvalScope::default()).await.unwrap();
    assert_eq!(host.take(), Vec::<Value>::new());

    host.closed.store(false, Ordering::Relaxed);
    let row = json!({ "id": "plug", "patchId": "plug", "name": file, "disabled": false, "fiberState": "active" });
    bridge.push_event("loader/entries", json!({ "entries": [row], "reloaded": false })).await;
    let _ = bridge.eval_expression("1", &EvalScope::default()).await.unwrap();
    let sent = host.take();
    assert_eq!((sent.len(), &sent[0]["config"]["title"]), (1, &json!("a")));
    bridge.shutdown().await.unwrap();
}
