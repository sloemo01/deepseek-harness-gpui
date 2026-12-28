//! Tools, commands and agent presets that a plugin registers after its
//! activation was reported, or removes while it runs on.

use std::{
    cell::Cell,
    collections::{HashMap, HashSet},
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicU64, Ordering},
    },
};

use dsh_prelude::serde_json::{self, Value};

use super::{JsBridge, JsCommandMirrorService, JsHostServiceHandler, JsToolMirrorService};
use crate::{Context, Plugin, Runtime};

type Removal = Box<dyn FnOnce() + Send>;

thread_local! {
    static WORKER_CHANGE: Cell<bool> = const { Cell::new(false) };
}

/// Repeat in a native registry what a plugin did in the worker's. The worker
/// told its plugins inside the plugin's own call, as the original does, so a
/// listener that passes changes on to them leaves this one out.
pub fn repeat_worker_change<T>(change: impl FnOnce() -> T) -> T {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            WORKER_CHANGE.set(self.0);
        }
    }
    let _restore = Restore(WORKER_CHANGE.replace(true));
    change()
}

/// Whether the change a registry is telling of is one the worker's plugins
/// know. Registries tell on the thread that changes them.
pub fn is_worker_change() -> bool {
    WORKER_CHANGE.get()
}

#[derive(Default)]
struct Mirrors {
    tools: Option<Arc<JsToolMirrorService>>,
    commands: Option<Arc<JsCommandMirrorService>>,
    bridge: Option<Weak<dyn JsBridge>>,
}

#[derive(Default)]
struct Held {
    removals: HashMap<String, Removal>,
    /// Removed by the plugin before its row's report was mirrored.
    gone: HashSet<String>,
}

/// The host's registrations of one worker, by callback id.
#[derive(Default)]
pub struct LateRegistrations {
    mirrors: Mutex<Mirrors>,
    held: Mutex<Held>,
    /// The running rows by id, which own the presets of their plugins.
    rows: Mutex<HashMap<String, Context>>,
    /// The presets of the rows, by row and preset id.
    presets: Mutex<HashMap<(String, String), Runtime>>,
    /// Those the plugin registered by itself, with the worker it ran in.
    called: Mutex<HashMap<(String, String), u64>>,
    workers: AtomicU64,
}

struct Preset<'a>(&'a Value);

#[dsh_prelude::async_trait]
impl Plugin for Preset<'_> {
    fn name(&self) -> &'static str {
        "agent-preset"
    }

    async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
        super::preset_mirror(ctx)?.0.mirror_preset(ctx, self.0).await
    }
}

impl LateRegistrations {
    /// Take the mirrors `ctx` has. Rows of one worker share them. `row` counts
    /// as running until `ctx` ends.
    pub(super) fn arm(&self, row: &str, ctx: &Context, bridge: &Arc<dyn JsBridge>) -> anyhow::Result<()> {
        let (id, scope, owner) = (row.to_owned(), ctx.scope_key(), Arc::downgrade(bridge));
        ctx.effect(move || async move {
            let Some(bridge) = owner.upgrade() else { return };
            let Some(late) = bridge.late_registrations() else { return };
            let ended = {
                let mut rows = late.rows.lock().expect("running rows poisoned");
                rows.get(&id).is_some_and(|ctx| ctx.scope_key() == scope).then(|| rows.remove(&id))
            };
            if ended.is_some() {
                late.end_presets(|(row, _)| *row == id).await;
            }
        })?;
        self.rows.lock().expect("running rows poisoned").insert(row.to_owned(), ctx.clone());
        let mut mirrors = self.mirrors.lock().expect("registration mirrors poisoned");
        if let Some(tools) = ctx.get_str::<JsToolMirrorService>(super::JS_TOOL_MIRROR_SERVICE_KEY) {
            mirrors.tools = Some(tools);
        }
        if let Some(commands) = ctx.get_str::<JsCommandMirrorService>(super::JS_COMMAND_MIRROR_SERVICE_KEY) {
            mirrors.commands = Some(commands);
        }
        mirrors.bridge = Some(Arc::downgrade(bridge));
        Ok(())
    }

    /// Register a preset for `row`, until the plugin removes it or the row ends.
    pub(super) async fn add_preset(&self, row: &str, preset: &Value) -> anyhow::Result<()> {
        let ctx = self.rows.lock().expect("running rows poisoned").get(row).cloned();
        let ctx = ctx.ok_or_else(|| anyhow::anyhow!("the plugin {row} has ended"))?;
        let mut runtime = ctx.child_runtime();
        // The plugin reads why, not that a mount of this file failed.
        runtime.mount(&Preset(preset)).await.map_err(|error| anyhow::anyhow!("{}", error.root_cause()))?;
        let ended = {
            let rows = self.rows.lock().expect("running rows poisoned");
            if rows.get(row).is_some_and(|now| now.scope_key() == ctx.scope_key()) {
                let key = (row.to_owned(), preset["id"].as_str().unwrap_or_default().to_owned());
                self.presets.lock().expect("held presets poisoned").insert(key, runtime)
            } else {
                Some(runtime)
            }
        };
        if let Some(ended) = ended {
            ended.shutdown().await;
        }
        Ok(())
    }

    /// The plugin registers a preset outside the report of its start. One it
    /// registered so in a worker that has ended is replaced.
    async fn call_preset(&self, row: &str, preset: &Value) -> anyhow::Result<()> {
        let key = (row.to_owned(), preset["id"].as_str().unwrap_or_default().to_owned());
        let worker = self.workers.load(Ordering::Relaxed);
        let former = self.called.lock().expect("called presets poisoned").insert(key.clone(), worker);
        if former.is_some_and(|former| former != worker) {
            self.end_presets(|held| *held == key).await;
        }
        self.add_preset(row, preset).await
    }

    fn take_presets(&self, taken: impl Fn(&(String, String)) -> bool) -> Vec<Runtime> {
        let mut presets = self.presets.lock().expect("held presets poisoned");
        let keys: Vec<_> = presets.keys().filter(|key| taken(key)).cloned().collect();
        keys.iter().filter_map(|key| presets.remove(key)).collect()
    }

    async fn end_presets(&self, ended: impl Fn(&(String, String)) -> bool) {
        for runtime in self.take_presets(ended) {
            runtime.shutdown().await;
        }
    }

    /// Mirror a registration and keep its removal until the plugin or its row
    /// asks for it. One the plugin has removed already is not mirrored.
    pub(super) fn mirror(
        &self,
        callback_id: &str,
        mirror: impl FnOnce() -> Result<Removal, String>,
    ) -> Result<(), String> {
        // Held over the mirroring, so that no removal falls between the two.
        let mut held = self.held.lock().expect("held registrations poisoned");
        if !held.gone.remove(callback_id) {
            let removal = repeat_worker_change(mirror)?;
            held.removals.insert(callback_id.to_owned(), removal);
        }
        Ok(())
    }

    /// The row ended: remove what is left of its registration.
    pub(super) fn release(&self, callback_id: &str) {
        let removal = {
            let mut held = self.held.lock().expect("held registrations poisoned");
            held.gone.remove(callback_id);
            held.removals.remove(callback_id)
        };
        if let Some(removal) = removal {
            repeat_worker_change(removal);
        }
    }

    /// The plugin removed it, perhaps before the report naming it was mirrored.
    fn remove(&self, callback_id: &str) {
        let removal = {
            let mut held = self.held.lock().expect("held registrations poisoned");
            let removal = held.removals.remove(callback_id);
            if removal.is_none() {
                held.gone.insert(callback_id.to_owned());
            }
            removal
        };
        if let Some(removal) = removal {
            repeat_worker_change(removal);
        }
    }

    fn add(&self, params: &Value) -> Result<(), String> {
        let (tools, commands, bridge) = {
            let mirrors = self.mirrors.lock().expect("registration mirrors poisoned");
            (mirrors.tools.clone(), mirrors.commands.clone(), mirrors.bridge.as_ref().and_then(Weak::upgrade))
        };
        let bridge = bridge.ok_or("the plugin worker is gone")?;
        let capture = &params["capture"];
        let read = |error: serde_json::Error| format!("invalid registration: {error}");
        let callback_id = capture["callbackId"].as_str().unwrap_or_default();
        if params["kind"] == "tool" {
            let mirror = tools.ok_or("this profile has no tools")?;
            let tool = serde_json::from_value(capture.clone()).map_err(read)?;
            self.mirror(callback_id, || mirror.0.mirror_tool(&tool, bridge))
        } else {
            let mirror = commands.ok_or("this profile has no commands")?;
            let command = serde_json::from_value(capture.clone()).map_err(read)?;
            self.mirror(callback_id, || mirror.0.mirror_command(&command, bridge))
        }
    }
}

#[dsh_prelude::async_trait]
impl JsHostServiceHandler for LateRegistrations {
    async fn call(&self, service: &str, params: Value) -> Result<Option<Value>, String> {
        match service {
            "registrations/add" => self.add(&params)?,
            "registrations/remove" => self.remove(params["callbackId"].as_str().unwrap_or_default()),
            "registrations/addPreset" => {
                let row = params["row"].as_str().unwrap_or_default();
                self.call_preset(row, &params["preset"]).await.map_err(|error| error.to_string())?;
            }
            "registrations/removePreset" => {
                self.end_presets(|(row, id)| params["row"] == **row && params["id"] == **id).await;
            }
            _ => return Ok(None),
        }
        Ok(Some(Value::Null))
    }

    fn worker_exited(&self) {
        self.workers.fetch_add(1, Ordering::Relaxed);
        let held = std::mem::take(&mut *self.held.lock().expect("held registrations poisoned"));
        held.removals.into_values().for_each(repeat_worker_change);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

    #[test]
    fn a_removal_may_arrive_before_the_report_is_mirrored() {
        let late = LateRegistrations::default();
        let (mirrored, removed) = (AtomicUsize::new(0), Arc::new(AtomicUsize::new(0)));
        let mirror = || {
            mirrored.fetch_add(1, SeqCst);
            let removed = removed.clone();
            Ok(Box::new(move || drop(removed.fetch_add(1, SeqCst))) as Removal)
        };
        late.remove("early");
        late.mirror("early", mirror).unwrap();
        assert_eq!(mirrored.load(SeqCst), 0, "a removed tool came back");
        late.mirror("kept", mirror).unwrap();
        late.remove("kept");
        late.release("kept");
        assert_eq!((mirrored.load(SeqCst), removed.load(SeqCst)), (1, 1));
        late.mirror("kept", mirror).unwrap();
        assert_eq!(mirrored.load(SeqCst), 2, "a row that ended leaves nothing behind");
        late.worker_exited();
        assert_eq!(removed.load(SeqCst), 2);
    }
}
