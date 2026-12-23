use super::{NativeFactory, Registry, subagent_service::NativeSubagentService};
use dsh_cordis::{
    Context, Plugin, Runtime,
    js_bridge::{EvalScope, JsBridge},
};
use dsh_core_scope::units::u041a::{PRESET_REGISTRATION_SCOPE_SERVICE, ScopeKey};
use dsh_prelude::{
    anyhow::{Result, anyhow},
    async_trait,
    serde_json::Value,
};
use dsh_preset_agent_preset::units::u102a as declaration;
use dsh_preset_agent_preset_registry::units::u103b::{
    self as presets, PresetMounter, RegistryPlugin,
};
use dsh_preset_persona::units::u103b as persona;
use dsh_vendor_loader::units::u101b::{LIVE_LOADER_SERVICE_KEY, LiveLoader};
use std::sync::Arc;

pub const PRESET_RECORDING_SCOPE_SERVICE: &str = "agentPresetRecordingScope";

struct PresetRoutingScopeProvider(ScopeKey);

#[async_trait]
impl Plugin for PresetRoutingScopeProvider {
    fn name(&self) -> &'static str {
        "agent-preset/routing-scope"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        ctx.provide(PRESET_REGISTRATION_SCOPE_SERVICE, Arc::new(self.0))?;
        Ok(())
    }
}

struct PresetRegistryFactory(Arc<dyn PresetMounter>);

impl NativeFactory for PresetRegistryFactory {
    fn required_services(&self) -> &[String] {
        &[]
    }

    fn supports_live_config(&self) -> bool {
        true
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        let default = match config.get("default") {
            None => None,
            Some(Value::String(id)) => Some(id.clone()),
            _ => return Err(anyhow!("agent preset registry default must be a string")),
        };
        let selected = match &config["selectedDefault"] {
            Value::Null => None,
            Value::String(value) => Some(value.clone()),
            _ => {
                return Err(anyhow!(
                    "agent preset registry selectedDefault must be a string"
                ));
            }
        };
        let config = presets::AgentPresetRegistryConfig { default, selected_default: selected };
        let registry = presets::Registry::from_config(self.0.clone(), config);
        Ok(Arc::new(RegistryPlugin(Arc::new(registry))))
    }
}

/// Register declaration factories that need no launch-process implementation.
///
/// These rows may appear inside declarative preset documents even when the
/// preset registry itself is supplied later by the runtime owner.
pub fn register_preset_declarations(registry: &mut Registry) {
    registry.register_default(
        "@deepseek-ai/dsh-agent-preset",
        Arc::new(declaration::Factory::default()),
    );
    registry.register_default(
        "@deepseek-ai/dsh-persona",
        Arc::new(persona::Factory::default()),
    );
}

/// Native factories take precedence over the legacy module resolver for these rows.
pub fn register_presets(registry: &mut Registry, mounter: Arc<dyn PresetMounter>) -> Result<()> {
    registry.register(
        "@deepseek-ai/dsh-agent-preset-registry",
        Arc::new(PresetRegistryFactory(mounter)),
    )?;
    register_preset_declarations(registry);
    Ok(())
}

/// Let the presets run their plugins again whenever `live` mounted the app's
/// own rows in a new plugin worker.
pub fn restart_presets_with(live: &LiveLoader) {
    live.on_remounted(|ctx| {
        Box::pin(async move {
            if let Some(presets) = ctx.get::<presets::Registry>(presets::SERVICE) {
                presets.worker_restarted(&ctx).await;
            }
        })
    });
}

/// Seeds a scoped preset runtime with the service implementations visible to
/// the registry activation. Values are shared `Arc`s, not payload copies; the
/// child runtime's service map itself is private, so services mounted by the
/// preset cannot leak into the host realm.
struct ServiceSnapshotProvider(
    Vec<(
        std::borrow::Cow<'static, str>,
        Arc<dyn std::any::Any + Send + Sync>,
    )>,
);

#[async_trait]
impl Plugin for ServiceSnapshotProvider {
    fn name(&self) -> &'static str {
        "agent-preset/service-snapshot"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        for (key, value) in &self.0 {
            // The Loader's own bridge provider is mounted before this provider;
            // preserving it avoids a false ServiceOccupied error while all host
            // services become visible to preset consumers.
            // The app's live loader changes the app's rows; the preset's own
            // takes this key once its rows run.
            if ctx.has(key.as_ref()) || key == LIVE_LOADER_SERVICE_KEY {
                continue;
            }
            ctx.provide_erased(key.clone(), value.clone())?;
        }
        Ok(())
    }
}

fn assign_entry_ids(rows: &mut [Value], preset: &str, path: &mut Vec<usize>) {
    for (index, row) in rows.iter_mut().enumerate() {
        path.push(index + 1);
        let generated = format!(
            "{preset}:{}",
            path.iter()
                .map(usize::to_string)
                .collect::<Vec<_>>()
                .join(".")
        );
        if let Some(object) = row.as_object_mut() {
            let needs_generated_id = match object.get("id") {
                None => true,
                Some(Value::String(id)) => id.is_empty(),
                _ => false,
            };
            if needs_generated_id {
                object.insert("id".to_owned(), Value::String(generated));
            }
            if object.get("group").and_then(Value::as_bool) == Some(true) {
                if let Some(children) = object.get_mut("config").and_then(Value::as_array_mut) {
                    assign_entry_ids(children, preset, path);
                }
            }
        }
        path.pop();
    }
}

/// Prepare declarative preset rows for the Rust flat activation engine.
///
/// The TypeScript EntryTree accepts omitted ids and generates stable tree
/// keys. The Rust activation engine requires an id for diagnostics, so the
/// production mounter derives deterministic path ids inside the preset
/// namespace. Existing explicit ids are authoritative and duplicates remain
/// loader errors.
pub fn prepare_preset_entries(preset: &str, plugins: &Value) -> Result<Vec<Value>> {
    let mut rows = plugins
        .as_array()
        .cloned()
        .ok_or_else(|| anyhow!("the composition must be a top-level list of plugin rows"))?;
    assign_entry_ids(&mut rows, preset, &mut Vec::new());
    Ok(rows)
}

/// Native scoped Loader mounter used by production boot.
pub struct LoaderPresetMounter {
    registry: super::Registry,
    bridge: Arc<dyn JsBridge>,
    base_scope: EvalScope,
}

impl LoaderPresetMounter {
    pub fn new(
        registry: super::Registry,
        bridge: Arc<dyn JsBridge>,
        base_scope: EvalScope,
    ) -> Self {
        Self {
            registry,
            bridge,
            base_scope,
        }
    }
}

struct LoaderMountedPreset {
    runtime: std::sync::Mutex<Option<Runtime>>,
    /// What was mounted, for mounting it again in a new worker.
    rows: Vec<Value>,
    diagnostics: std::sync::Mutex<Vec<String>>,
    routing_key: u64,
    /// Held while the rows are mounted again or disposed.
    changing: dsh_prelude::tokio::sync::Mutex<()>,
}

impl LoaderMountedPreset {
    fn new(booted: dsh_vendor_loader::units::u101b::Booted, rows: Vec<Value>, routing_key: u64) -> Self {
        let diagnostics = booted
            .warnings
            .iter()
            .map(|warning| {
                let detail = warning
                    .message
                    .strip_prefix("missing required services: ")
                    .map_or_else(
                        || warning.message.clone(),
                        |missing| format!("waiting for {missing}"),
                    );
                format!("{} ({}): {detail}", warning.id, warning.name)
            })
            .collect();
        Self {
            runtime: std::sync::Mutex::new(Some(booted.runtime)),
            rows,
            diagnostics: std::sync::Mutex::new(diagnostics),
            routing_key,
            changing: dsh_prelude::tokio::sync::Mutex::new(()),
        }
    }
}

#[async_trait]
impl presets::MountedPreset for LoaderMountedPreset {
    async fn diagnostic(&self) -> Option<String> {
        let diagnostics = self.diagnostics.lock().unwrap();
        (!diagnostics.is_empty()).then(|| diagnostics.join("\n"))
    }

    fn bind(&self, _agent: &Context) -> Result<()> {
        // Scope parentage is owned by the registry so that replacement and
        // inheritance share one exact-revision ledger. The mounted runtime is
        // already independent; no per-agent activation is copied.
        Ok(())
    }

    fn routing_key(&self) -> Option<u64> {
        Some(self.routing_key)
    }

    async fn dispose(&self) {
        let _changing = self.changing.lock().await;
        let runtime = self.runtime.lock().unwrap().take();
        if let Some(runtime) = runtime {
            runtime.shutdown().await;
        }
    }

    async fn worker_restarted(&self) {
        let _changing = self.changing.lock().await;
        let live = self.runtime.lock().unwrap().as_ref()
            .and_then(|runtime| runtime.get::<LiveLoader>(LIVE_LOADER_SERVICE_KEY));
        let Some(live) = live else { return };
        live.worker_exited();
        let change = match live.reconcile(self.rows.clone()).await {
            Ok(change) => change,
            Err(error) => {
                dsh_prelude::tracing::warn!(error = format!("{error:#}"), "mounting a preset's plugins again failed");
                return;
            }
        };
        let mut diagnostics = self.diagnostics.lock().unwrap();
        let before = std::mem::take(&mut *diagnostics);
        *diagnostics = change
            .warnings
            .iter()
            .map(|warning| {
                // A row that waited before still does; that line names the service.
                let row = format!("{} (", warning.id);
                let known = before.iter().find(|line| warning.message == "missing required services" && line.starts_with(&row));
                known.cloned().unwrap_or_else(|| format!("{} ({}): {}", warning.id, warning.name, warning.message))
            })
            .collect();
    }

    fn service(&self, key: &str) -> Option<Arc<dyn std::any::Any + Send + Sync>> {
        self.runtime
            .lock()
            .unwrap()
            .as_ref()
            .and_then(|runtime| runtime.get_erased(key))
    }

    fn leaked_services(&self) -> Vec<String> {
        // Child runtimes have a private service map. Host services are copied
        // into the map as immutable Arc references; preset-owned services never
        // write back into the host map, so a root-realm leak is impossible in
        // this runtime model.
        Vec::new()
    }

    fn modules(&self) -> Vec<presets::ActiveCompositionModule> {
        let loader = self.runtime.lock().unwrap().as_ref()
            .and_then(|runtime| runtime.get::<dsh_vendor_loader::units::u101b::LoaderService>("loader"));
        loader
            .map(|loader| loader.entries())
            .unwrap_or_default()
            .into_iter()
            .filter(|entry| entry.fiber_live && !entry.is_tree && !entry.disabled)
            // Rows of a preset resolve from the profile, like its own rows.
            .map(|entry| presets::ActiveCompositionModule {
                module_name: entry.name,
                base_url: None,
                use_host_base: true,
            })
            .collect()
    }
}

#[async_trait]
impl PresetMounter for LoaderPresetMounter {
    async fn mount(
        &self,
        ctx: &Context,
        definition: &presets::Definition,
    ) -> Result<Arc<dyn presets::MountedPreset>> {
        let snapshot = ServiceSnapshotProvider(ctx.erased_service_snapshot());
        let scope = ScopeKey::new();
        let routing_key = scope.id();
        let routing_provider = PresetRoutingScopeProvider(scope);
        let rows = prepare_preset_entries(&definition.id, &definition.plugins)?;
        let mut scope = self
            .base_scope
            .clone()
            .with_service(PRESET_REGISTRATION_SCOPE_SERVICE, Value::from(routing_key))
            .with_service(
                PRESET_RECORDING_SCOPE_SERVICE,
                Value::from(format!("preset:{}", definition.id)),
            );
        if let Some(service) = ctx.get::<NativeSubagentService>("subagents.runtime") {
            scope = scope.with_service("subagentSnapshot", service.mirror_snapshot());
        }
        let booted = dsh_vendor_loader::units::u101b::activate_scoped_with(
            rows.clone(),
            &self.registry,
            self.bridge.clone(),
            scope,
            &[],
            &[&routing_provider, &snapshot],
        )
        .await?;
        let failed = booted
            .warnings
            .iter()
            .filter(|warning| !warning.message.starts_with("missing required services: "))
            .map(|warning| format!("{} ({}): {}", warning.id, warning.name, warning.message))
            .collect::<Vec<_>>();
        if !failed.is_empty() {
            let mut runtime = Some(booted.runtime);
            if let Some(runtime) = runtime.take() {
                runtime.shutdown().await;
            }
            return Err(anyhow!(failed.join("\n")));
        }
        Ok(Arc::new(LoaderMountedPreset::new(booted, rows, routing_key)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_cordis::{
        Context, Runtime,
        js_bridge::{DisabledJsBridge, EvalScope},
    };
    use dsh_prelude::{async_trait, serde_json::json};
    use dsh_vendor_loader::units::u101b::activate;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[derive(Default)]
    struct Mount(AtomicUsize);

    #[async_trait]
    impl presets::MountedPreset for Mount {
        async fn diagnostic(&self) -> Option<String> {
            None
        }
        fn bind(&self, _: &Context) -> Result<()> {
            Ok(())
        }
        async fn dispose(&self) {
            self.0.fetch_add(1, Ordering::Relaxed);
        }
    }

    struct Mounter(Arc<Mount>);

    #[async_trait]
    impl PresetMounter for Mounter {
        async fn mount(
            &self,
            _: &Context,
            definition: &presets::Definition,
        ) -> Result<Arc<dyn presets::MountedPreset>> {
            assert_eq!(definition.plugins[0]["disabled"]["__jsExpr"], "false");
            Ok(self.0.clone())
        }
    }

    struct Agent(Arc<presets::Registry>);

    #[async_trait]
    impl Plugin for Agent {
        fn name(&self) -> &'static str {
            "agent"
        }
        async fn apply(&self, ctx: &Context) -> Result<()> {
            assert_eq!(self.0.bind(None, ctx).await?, "standard");
            Ok(())
        }
    }

    #[tokio::test]
    async fn shipped_registry_has_one_owner_and_only_web_supplies_a_default() {
        use crate::units::u093a::{compose_entries, embedded_bundle_patches, parse_patch_list, template};
        use dsh_cordis::js_bridge::JsServiceSource;
        use std::path::Path;

        const PACKAGE: &str = "@deepseek-ai/dsh-agent-preset-registry";
        for profile in ["acp", "sdk", "headless", "web"] {
            let mut layers = Vec::new();
            for bundle in template(profile).unwrap() {
                for (path, body) in embedded_bundle_patches(bundle).unwrap() {
                    layers.push(parse_patch_list("dsh", Path::new(path), body, "bundle").unwrap());
                }
            }
            let entries = compose_entries(&layers);
            let mut rows = entries.into_iter().filter(|row| {
                row["id"] == "agent-preset-registry" || row["name"] == PACKAGE
            });
            let row = rows.next().expect("base owns the registry");
            assert!(rows.next().is_none(), "duplicate registry in {profile}");
            assert_eq!(row["name"], PACKAGE);
            assert_eq!(row["id"], "agent-preset-registry");
            let enabled = matches!(profile, "headless" | "web");
            assert_eq!(row["disabled"], !enabled, "{profile}");
            if !enabled {
                continue;
            }
            let mut registry = Registry::default();
            register_presets(&mut registry, Arc::new(Mounter(Arc::new(Mount::default())))).unwrap();
            assert!(registry.has_native(PACKAGE));
            // Only the real registry row and an in-memory declaration are activated.
            let loaded = activate(
                vec![row, json!({"id":"definition", "name":"@deepseek-ai/dsh-agent-preset",
                    "config":{"id":"standard","plugins":[{"name":"child", "disabled":{"__jsExpr":"false"}}]}})],
                &registry,
                Arc::new(DisabledJsBridge::default()),
                EvalScope::default(),
                &["agent-preset-registry".to_owned(), "definition".to_owned()],
            ).await.unwrap();
            let presets = loaded.runtime.get::<presets::Registry>(presets::SERVICE).unwrap();
            let projection = loaded.runtime.get::<JsServiceSource>("agentPresetDefaultId").unwrap();
            let expected = (profile == "web").then_some("standard");
            assert_eq!(presets.default_id().as_deref(), expected);
            assert_eq!((projection.0)(), json!(expected));
            assert_eq!(presets.resolve(Some("standard")).await.unwrap().is_default, expected.is_some());
            if expected.is_none() {
                assert!(presets.resolve(None).await.unwrap_err().to_string().contains("agent-preset/no-default"));
                assert!(presets.acquire_scope(None).await.is_err());
            }
            presets.set_default(Some("standard".into()));
            assert_eq!(presets.resolve(None).await.unwrap().id, "standard");
            assert_eq!((projection.0)(), json!("standard"));
            presets.set_default(None);
            assert_eq!(presets.default_id().as_deref(), expected);
            assert_eq!((projection.0)(), json!(expected));
            loaded.runtime.shutdown().await;
        }
    }

    /// A row that keeps the context it ran in.
    #[derive(Default)]
    struct Row(std::sync::Mutex<Option<Context>>);

    #[async_trait]
    impl Plugin for Row {
        fn name(&self) -> &'static str {
            "row"
        }
        async fn apply(&self, ctx: &Context) -> Result<()> {
            *self.0.lock().unwrap() = Some(ctx.clone());
            Ok(())
        }
    }

    struct RowFactory;

    impl NativeFactory for RowFactory {
        fn required_services(&self) -> &[String] {
            &[]
        }
        fn create(&self, _: Value) -> Result<Arc<dyn Plugin>> {
            Ok(Arc::new(Row::default()))
        }
    }

    #[tokio::test]
    async fn a_mounted_preset_names_the_rows_it_runs() {
        let mut registry = Registry::default();
        registry.register_default("runs", Arc::new(RowFactory));
        registry.register_default("off", Arc::new(RowFactory));
        let mounter = LoaderPresetMounter::new(registry, Arc::new(DisabledJsBridge::default()), EvalScope::default());
        let definition: presets::Definition = dsh_prelude::serde_json::from_value(json!({
            "id": "standard", "plugins": [{ "name": "runs" }, { "name": "off", "disabled": true }]
        }))
        .unwrap();
        let mut runtime = Runtime::new();
        let row = Row::default();
        runtime.mount(&row).await.unwrap();
        let host = row.0.lock().unwrap().clone().unwrap();
        let mounted = mounter.mount(&host, &definition).await.unwrap();
        let names: Vec<_> = mounted.modules().into_iter().map(|module| (module.module_name, module.use_host_base)).collect();
        assert_eq!(names, [("runs".to_owned(), true)]);
        mounted.dispose().await;
        assert!(mounted.modules().is_empty());
    }

    /// A plugin can declare a preset while the app runs.
    #[tokio::test]
    async fn a_preset_mounts_after_the_app_has_its_live_loader() {
        let mut registry = Registry::default();
        registry.register_default("runs", Arc::new(RowFactory));
        let mounter = LoaderPresetMounter::new(registry, Arc::new(DisabledJsBridge::default()), EvalScope::default());
        let definition: presets::Definition =
            dsh_prelude::serde_json::from_value(json!({ "id": "late", "plugins": [{ "name": "runs" }] })).unwrap();
        let mut runtime = Runtime::new();
        let row = Row::default();
        runtime.mount(&row).await.unwrap();
        let host = row.0.lock().unwrap().clone().unwrap();
        host.provide(LIVE_LOADER_SERVICE_KEY, Arc::new("the app's")).unwrap();
        let mounted = mounter.mount(&host, &definition).await.unwrap();
        assert_eq!(mounted.modules().len(), 1);
        mounted.dispose().await;
        assert_eq!(*host.get::<&str>(LIVE_LOADER_SERVICE_KEY).unwrap(), "the app's");
    }

    /// A plugin's crash ends the worker the rows of every preset ran in.
    #[tokio::test]
    async fn presets_run_their_plugins_again_in_a_new_worker() {
        use dsh_cordis::js_bridge::{JsBridge, NodeJsBridge};
        use dsh_vendor_loader::units::u101b::{LegacyModule, LegacyResolver};

        let _turn = super::super::agent_plane_bridge::tests::ONE_WORKER.lock().await;

        const RAN: &str = "globalThis.__ran ?? []";

        struct Files(String);
        impl LegacyResolver for Files {
            fn resolve(&self, _: &str, name: &str) -> Result<Option<LegacyModule>> {
                Ok(name.starts_with("./").then(|| LegacyModule { specifier: name.to_owned(), base_url: Some(self.0.clone()) }))
            }
        }

        let directory = tempfile::tempdir().unwrap();
        let probe = "export function apply(ctx, config) { (globalThis.__ran ??= []).push(config.name) }";
        std::fs::write(directory.path().join("probe.mjs"), probe).unwrap();
        let files = || {
            let mut registry = Registry::default();
            registry.set_legacy_resolver(Arc::new(Files(directory.path().to_string_lossy().into_owned())));
            registry
        };
        let row = |id: &str| json!({ "id": id, "name": "./probe.mjs", "config": { "name": id } });
        let entries = vec![
            json!({ "id": "registry", "name": "@deepseek-ai/dsh-agent-preset-registry", "config": { "default": "one" } }),
            row("app"),
            json!({ "id": "definition", "name": "@deepseek-ai/dsh-agent-preset",
                "config": { "id": "one", "plugins": [row("preset")] } }),
        ];
        let bridge = Arc::new(NodeJsBridge::default());
        let scope = EvalScope::default();
        let mounter = LoaderPresetMounter::new(files(), bridge.clone(), scope.clone());
        let mut registry = files();
        register_presets(&mut registry, Arc::new(mounter)).unwrap();
        let loaded = activate(entries.clone(), &registry, bridge.clone(), scope.clone(), &[]).await.unwrap();
        restart_presets_with(&loaded.live);
        let presets = loaded.runtime.get::<presets::Registry>(presets::SERVICE).unwrap();
        let ran = || async { bridge.eval_expression(RAN, &scope).await.unwrap().into_json() };
        // Settled, so that the preset's rows ran.
        assert_eq!(presets.roster().await.len(), 1);
        assert_eq!(ran().await, json!(["app", "preset"]));

        let _ = bridge.eval_expression("process.exit(3)", &scope).await;
        assert!(loaded.live.worker_exited());
        loaded.live.reconcile(entries.clone()).await.unwrap();
        assert_eq!(ran().await, json!(["app", "preset"]), "a new worker, where each ran once");

        // An ordinary reload leaves the preset's rows alone.
        loaded.live.reconcile(entries).await.unwrap();
        assert_eq!(ran().await, json!(["app", "preset"]));
        loaded.runtime.shutdown().await;
    }

    #[tokio::test]
    async fn declarative_preset_retains_mounted_revision_and_defers_child_expression() {
        {
            let mount = Arc::new(Mount::default());
            let mut registry = Registry::default();
            register_presets(&mut registry, Arc::new(Mounter(mount.clone()))).unwrap();
            let entries = vec![
                json!({"id":"definition", "name":"@deepseek-ai/dsh-agent-preset",
                    "config":{"id":"standard","plugins":[{"name":"child", "disabled":{"__jsExpr":"false"}}]}}),
                json!({"id":"registry", "name":"@deepseek-ai/dsh-agent-preset-registry","config":{"default":"standard"}}),
            ];
            let loaded = activate(
                entries,
                &registry,
                Arc::new(DisabledJsBridge::default()),
                EvalScope::default(),
                &["definition".to_owned()],
            )
            .await
            .unwrap();
            let presets = loaded
                .runtime
                .get::<presets::Registry>(presets::SERVICE)
                .unwrap();
            assert!(presets.roster().await[0].is_default);
            assert!(
                presets
                    .document("standard")
                    .unwrap()
                    .content
                    .contains("!!js")
            );
            let mut agent = Runtime::new();
            agent.mount(&Agent(presets.clone())).await.unwrap();
            loaded.runtime.shutdown().await;
            assert!(presets.roster().await.is_empty());
            assert_eq!(mount.0.load(Ordering::Relaxed), 0);
            agent.shutdown().await;
            assert_eq!(mount.0.load(Ordering::Relaxed), 1);
        }
    }
}
