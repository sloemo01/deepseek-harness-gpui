//! Entry resolution and service-driven activation on the canonical Rust Cordis runtime.

use dsh_cordis::{
    Context, Plugin, Runtime,
    js_bridge::{EvalScope, JsBridge, JsBridgePlugin, JsBridgeProvider, JsPluginSpec},
};
use dsh_prelude::{
    anyhow::{Result, anyhow, bail, ensure},
    async_trait,
    serde_json::{Value, json},
};
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, OnceLock},
};

pub trait NativeFactory: Send + Sync {
    fn required_services(&self) -> &[String];
    /// Declarative containers can defer interpolation to their child activations.
    fn defers_config_interpolation(&self) -> bool {
        false
    }
    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>>;
}

/// Authorization and resolution of an explicitly supported legacy JS specifier.
/// The resolver supplies a package-specific base when needed.
pub trait LegacyResolver: Send + Sync {
    fn resolve(&self, id: &str, name: &str) -> Result<Option<LegacyModule>>;
}

#[derive(Debug, Clone)]
pub struct LegacyModule {
    pub specifier: String,
    pub base_url: Option<String>,
}

#[derive(Clone, Default)]
pub struct Registry {
    native: HashMap<String, Arc<dyn NativeFactory>>,
    legacy: Option<Arc<dyn LegacyResolver>>,
}

impl Registry {
    pub fn register(
        &mut self,
        name: impl Into<String>,
        factory: Arc<dyn NativeFactory>,
    ) -> Result<()> {
        let name = name.into();
        use std::collections::hash_map::Entry;
        match self.native.entry(name) {
            Entry::Vacant(slot) => {
                slot.insert(factory);
                Ok(())
            }
            Entry::Occupied(slot) => bail!("native plugin {} is already registered", slot.key()),
        }
    }

    pub fn set_legacy_resolver(&mut self, resolver: Arc<dyn LegacyResolver>) {
        self.legacy = Some(resolver);
    }

    /// Provide a shipped factory while retaining a factory explicitly installed by the launcher.
    pub fn register_default(&mut self, name: impl Into<String>, factory: Arc<dyn NativeFactory>) {
        self.native.entry(name.into()).or_insert(factory);
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Diagnostic {
    pub id: String,
    pub name: String,
    pub message: String,
}

#[derive(Debug)]
pub struct StartupError(pub Vec<Diagnostic>);

impl std::fmt::Display for StartupError {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(out, "required profile entries failed")?;
        for issue in &self.0 {
            write!(out, " [{}: {}]", issue.id, issue.message)?;
        }
        Ok(())
    }
}

impl std::error::Error for StartupError {}

/// One entry that activated through the legacy JavaScript compatibility
/// bridge because no native Rust factory is registered for its module.
/// Startup reports these escapes exactly: they are the precise remaining
/// native-parity gaps of the booted tree, in activation order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegacyEscape {
    pub id: String,
    pub name: String,
    pub specifier: String,
}

pub struct Booted {
    pub runtime: Runtime,
    pub active: Vec<String>,
    pub warnings: Vec<Diagnostic>,
    /// Entries running through the legacy bridge, in activation order.
    pub legacy_escapes: Vec<LegacyEscape>,
}

struct ScopeReader(OnceLock<Context>);

#[async_trait]
impl Plugin for ScopeReader {
    fn name(&self) -> &'static str {
        "cordis-loader-scope"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        self.0
            .set(ctx.clone())
            .map_err(|_| anyhow!("loader scope already mounted"))
    }
}

#[derive(Debug)]
struct Row {
    id: String,
    name: String,
    disabled: Option<Value>,
    config: Value,
    inject: Vec<String>,
    children: Option<Vec<Row>>,
}

impl Row {
    fn parse(value: Value) -> Result<Self> {
        let issues = dsh_cordis::js_bridge::validate_entry_options(&value, false);
        if let Some(issue) = issues.first() {
            bail!(
                "invalid loader entry {:?} {}: {}",
                value["id"],
                issue.path.join("."),
                issue.message
            );
        }
        let id = value["id"]
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or_else(|| anyhow!("loader entry requires id after composition"))?
            .to_owned();
        let name = value["name"].as_str().expect("validated name").to_owned();
        let inject = match &value["inject"] {
            Value::Array(names) => names
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect(),
            Value::Object(names) => names
                .iter()
                .filter(|(_, declaration)| {
                    declaration.as_bool() == Some(true) || declaration["required"] == true
                })
                .map(|(name, _)| name.to_owned())
                .collect(),
            _ => Vec::new(),
        };
        let children = if value["group"] == true {
            let rows = value["config"].as_array().expect("validated group config");
            Some(
                rows.iter()
                    .cloned()
                    .map(Self::parse)
                    .collect::<Result<_>>()?,
            )
        } else {
            None
        };
        Ok(Self {
            id,
            name,
            disabled: value.get("disabled").cloned(),
            config: value.get("config").cloned().unwrap_or_else(|| json!({})),
            inject,
            children,
        })
    }

    fn diagnostic(&self, message: impl Into<String>) -> Diagnostic {
        Diagnostic {
            id: self.id.clone(),
            name: self.name.clone(),
            message: message.into(),
        }
    }

    fn validate_ids(&self, ids: &mut HashSet<String>) -> Result<()> {
        ensure!(
            ids.insert(self.id.clone()),
            "duplicate loader entry id {:?}",
            self.id
        );
        if let Some(children) = &self.children {
            for child in children {
                child.validate_ids(ids)?;
            }
        }
        Ok(())
    }
}

enum Resolved {
    Native(Arc<dyn NativeFactory>),
    Legacy(LegacyModule, Vec<String>),
    Group,
}

impl Resolved {
    fn services(&self) -> &[String] {
        match self {
            Self::Native(factory) => factory.required_services(),
            Self::Legacy(_, inject) => inject,
            Self::Group => &[],
        }
    }
}

struct Pending {
    row: Row,
    resolved: Option<Resolved>,
}

impl From<Row> for Pending {
    fn from(row: Row) -> Self {
        Self {
            row,
            resolved: None,
        }
    }
}

async fn resolve(row: &Row, registry: &Registry, bridge: &dyn JsBridge) -> Result<Resolved> {
    if row.children.is_some() {
        return Ok(Resolved::Group);
    }
    if let Some(factory) = registry.native.get(&row.name) {
        return Ok(Resolved::Native(factory.clone()));
    }
    let module = match &registry.legacy {
        Some(resolver) => resolver.resolve(&row.id, &row.name)?,
        None => None,
    }
    .ok_or_else(|| anyhow!("no native or admitted legacy plugin for {:?}", row.name))?;
    let metadata = bridge
        .inspect_plugin(&module.specifier, module.base_url.as_deref())
        .await?;
    Ok(Resolved::Legacy(module, metadata.declared_inject))
}

/// Mount providers before waiting consumers. Required failures unwind the runtime.
/// Optional failures are returned as diagnostics once no further activation can progress.
pub async fn activate(
    entries: Vec<Value>,
    registry: &Registry,
    bridge: Arc<dyn JsBridge>,
    base_scope: EvalScope,
    required_ids: &[String],
) -> Result<Booted> {
    activate_with(entries, registry, bridge, base_scope, required_ids, &[]).await
}

/// Mount application-owned providers before resolving any profile entry.
pub async fn activate_with(
    entries: Vec<Value>,
    registry: &Registry,
    bridge: Arc<dyn JsBridge>,
    base_scope: EvalScope,
    required_ids: &[String],
    providers: &[&dyn Plugin],
) -> Result<Booted> {
    let rows: Vec<Row> = entries.into_iter().map(Row::parse).collect::<Result<_>>()?;
    let mut ids = HashSet::new();
    for row in &rows {
        row.validate_ids(&mut ids)?;
    }
    let mut runtime = Runtime::new();
    let provider = JsBridgeProvider::new(bridge.clone());
    let reader = ScopeReader(OnceLock::new());
    runtime.mount(&reader).await?;
    if let Err(error) = runtime.mount(&provider).await {
        runtime.shutdown().await;
        return Err(error);
    }
    for provider in providers {
        if let Err(error) = runtime.mount(*provider).await {
            runtime.shutdown().await;
            return Err(error);
        }
    }
    let context = reader.0.get().expect("mounted loader scope");
    let facade = provider.facade();
    let mut pending: Vec<Pending> = rows.into_iter().map(Into::into).collect();
    let mut active = Vec::new();
    let mut warnings = Vec::new();
    let mut legacy_escapes = Vec::new();
    // Entries observed in the activation stream, and the subset whose disabled
    // expression evaluated true. The oracle startup audit is explicit: required
    // ids missing from the tree or disabled do not affect startup; only an
    // enabled listed entry that failed to activate rejects boot.
    let mut seen_ids: HashSet<String> = HashSet::new();
    let mut disabled_ids: HashSet<String> = HashSet::new();
    loop {
        let mut progress = false;
        let mut waiting = Vec::new();
        let mut inactive = Vec::new();
        for Pending { mut row, resolved } in pending {
            seen_ids.insert(row.id.clone());
            let mut scope = base_scope.clone();
            scope.merge_context(context);
            match facade.resolve_disabled(row.disabled.as_ref(), &scope).await {
                Ok(true) => {
                    disabled_ids.insert(row.id.clone());
                    inactive.push(Pending { row, resolved });
                    continue;
                }
                Ok(false) => {}
                Err(error) => {
                    warnings.push(row.diagnostic(error.to_string()));
                    continue;
                }
            }
            let resolved = match resolved {
                Some(resolved) => resolved,
                None => match resolve(&row, registry, bridge.as_ref()).await {
                    Ok(resolved) => resolved,
                    Err(error) => {
                        warnings.push(row.diagnostic(format!("{error:#}")));
                        continue;
                    }
                },
            };
            if row
                .inject
                .iter()
                .chain(resolved.services())
                .any(|service| !runtime.has(service))
            {
                waiting.push(Pending {
                    row,
                    resolved: Some(resolved),
                });
                continue;
            }
            let mut escape = None;
            let result = match resolved {
                Resolved::Group => {
                    waiting.extend(
                        row.children
                            .take()
                            .expect("group row")
                            .into_iter()
                            .map(Pending::from),
                    );
                    Ok(())
                }
                Resolved::Native(factory) => {
                    let config = if factory.defers_config_interpolation() {
                        Ok(row.config.clone())
                    } else {
                        facade.interpolate_value(&row.config, &scope).await
                    };
                    match config
                        .map_err(Into::into)
                        .and_then(|config| factory.create(config))
                    {
                        Ok(plugin) => runtime.mount(plugin.as_ref()).await,
                        Err(error) => Err(error.into()),
                    }
                }
                Resolved::Legacy(module, _) => {
                    escape = Some(LegacyEscape {
                        id: row.id.clone(),
                        name: row.name.clone(),
                        specifier: module.specifier.clone(),
                    });
                    let mut spec = JsPluginSpec::new(&row.id, module.specifier)
                        .with_config(row.config.clone())
                        .with_inject(row.inject.clone());
                    spec.base_url = module.base_url;
                    runtime
                        .mount(&JsBridgePlugin::new(spec).with_scope(scope))
                        .await
                }
            };
            match result {
                Ok(()) => {
                    progress = true;
                    active.push(row.id);
                    if let Some(escape) = escape {
                        legacy_escapes.push(escape);
                    }
                }
                Err(error) => warnings.push(row.diagnostic(format!("{error:#}"))),
            }
        }
        if !progress {
            for item in waiting {
                let Row { inject, .. } = &item.row;
                let resolved = item.resolved.expect("waiting entry resolved");
                let missing: Vec<_> = inject
                    .iter()
                    .chain(resolved.services())
                    .filter(|key| !runtime.has(key))
                    .map(String::as_str)
                    .collect();
                warnings.push(
                    item.row
                        .diagnostic(format!("missing required services: {}", missing.join(", "))),
                );
            }
            break;
        }
        waiting.extend(inactive);
        pending = waiting;
    }

    let failed = required_ids
        .iter()
        .filter(|id| {
            seen_ids.contains(*id) && !disabled_ids.contains(*id) && !active.contains(id)
        })
        .map(|id| {
            warnings
                .iter()
                .find(|warning| &warning.id == id)
                .cloned()
                .unwrap_or_else(|| Diagnostic {
                    id: id.clone(),
                    name: String::new(),
                    message: "required entry did not activate".into(),
                })
        })
        .collect::<Vec<_>>();
    if !failed.is_empty() {
        runtime.shutdown().await;
        return Err(StartupError(failed).into());
    }
    Ok(Booted {
        runtime,
        active,
        warnings,
        legacy_escapes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_cordis::js_bridge::DisabledJsBridge;
    use dsh_prelude::tokio::{self};

    struct Provider;

    #[async_trait]
    impl Plugin for Provider {
        fn name(&self) -> &'static str {
            "provider"
        }
        async fn apply(&self, ctx: &Context) -> Result<()> {
            ctx.provide("data", Arc::new(21_u32))?;
            Ok(())
        }
    }

    struct Factory;

    impl NativeFactory for Factory {
        fn required_services(&self) -> &[String] {
            &[]
        }
        fn create(&self, _: Value) -> Result<Arc<dyn Plugin>> {
            Ok(Arc::new(Provider))
        }
    }

    #[tokio::test]
    async fn an_earlier_entry_waits_for_a_group_provider() {
        let mut registry = Registry::default();
        registry.register("provide", Arc::new(Factory)).unwrap();
        let rows = vec![
            json!({"id":"use", "name":"group", "group":true, "config":[], "inject":["data"]}),
            json!({"id":"provide", "name":"provide"}),
            json!({"id":"optional", "name":"absent"}),
        ];
        let boot = activate(
            rows,
            &registry,
            Arc::new(DisabledJsBridge::default()),
            EvalScope::default(),
            &["use".into()],
        )
        .await
        .unwrap();
        assert_eq!(boot.active, ["provide", "use"]);
        assert_eq!(boot.warnings[0].id, "optional");
        boot.runtime.shutdown().await;
    }

    struct AdmitAll;

    impl LegacyResolver for AdmitAll {
        fn resolve(&self, _id: &str, name: &str) -> Result<Option<LegacyModule>> {
            Ok(Some(LegacyModule {
                specifier: name.to_owned(),
                base_url: None,
            }))
        }
    }

    /// Bridge double that activates every legacy module without side effects.
    struct LegacyBridge;

    #[async_trait]
    impl dsh_cordis::js_bridge::JsBridge for LegacyBridge {
        fn backend_name(&self) -> &'static str {
            "legacy-test"
        }

        async fn eval_expression(
            &self,
            _: &str,
            _: &EvalScope,
        ) -> Result<dsh_cordis::js_bridge::EvalValue, dsh_cordis::js_bridge::JsBridgeError> {
            Ok(dsh_cordis::js_bridge::EvalValue::Value(json!(true)))
        }

        async fn inspect_plugin(
            &self,
            specifier: &str,
            _: Option<&str>,
        ) -> Result<dsh_cordis::js_bridge::JsPluginMetadata, dsh_cordis::js_bridge::JsBridgeError>
        {
            Ok(dsh_cordis::js_bridge::JsPluginMetadata {
                specifier: specifier.to_owned(),
                resolved_name: specifier.to_owned(),
                declared_inject: Vec::new(),
                has_default_export: false,
            })
        }

        async fn activate_plugin(
            &self,
            spec: &dsh_cordis::js_bridge::JsPluginSpec,
            _: &EvalScope,
        ) -> Result<dsh_cordis::js_bridge::JsActivation, dsh_cordis::js_bridge::JsBridgeError> {
            Ok(dsh_cordis::js_bridge::JsActivation {
                activation_id: spec.id.clone(),
                resolved_name: spec.specifier.clone(),
                declared_inject: Vec::new(),
                provided_services: Default::default(),
                effect_count: 0,
                logs: Vec::new(),
            })
        }

        async fn dispose_plugin(
            &self,
            _: &str,
        ) -> Result<dsh_cordis::js_bridge::JsDisposeReport, dsh_cordis::js_bridge::JsBridgeError>
        {
            Ok(dsh_cordis::js_bridge::JsDisposeReport::default())
        }

        async fn shutdown(&self) -> Result<(), dsh_cordis::js_bridge::JsBridgeError> {
            Ok(())
        }
    }

    fn legacy_registry() -> Registry {
        let mut registry = Registry::default();
        registry.set_legacy_resolver(Arc::new(AdmitAll));
        registry
    }

    #[tokio::test]
    async fn legacy_activations_are_reported_in_order() {
        let registry = legacy_registry();
        let boot = activate(
            vec![
                json!({"id":"first", "name":"@deepseek-ai/dsh-one"}),
                json!({"id":"second", "name":"@deepseek-ai/dsh-two"}),
            ],
            &registry,
            Arc::new(LegacyBridge),
            EvalScope::default(),
            &[],
        )
        .await
        .unwrap();
        assert_eq!(
            boot.legacy_escapes,
            [
                LegacyEscape {
                    id: "first".into(),
                    name: "@deepseek-ai/dsh-one".into(),
                    specifier: "@deepseek-ai/dsh-one".into(),
                },
                LegacyEscape {
                    id: "second".into(),
                    name: "@deepseek-ai/dsh-two".into(),
                    specifier: "@deepseek-ai/dsh-two".into(),
                },
            ]
        );
        boot.runtime.shutdown().await;
    }

    #[tokio::test]
    async fn native_entries_are_not_legacy_escapes() {
        let mut registry = legacy_registry();
        registry.register("provide", Arc::new(Factory)).unwrap();
        let boot = activate(
            vec![json!({"id":"native", "name":"provide"})],
            &registry,
            Arc::new(LegacyBridge),
            EvalScope::default(),
            &[],
        )
        .await
        .unwrap();
        assert!(boot.legacy_escapes.is_empty());
        boot.runtime.shutdown().await;
    }

    #[tokio::test]
    async fn absent_required_ids_do_not_fail_startup() {
        let mut registry = Registry::default();
        registry.register("provide", Arc::new(Factory)).unwrap();
        let boot = activate(
            vec![json!({"id":"provide", "name":"provide"})],
            &registry,
            Arc::new(DisabledJsBridge::default()),
            EvalScope::default(),
            &["provide".into(), "webserver".into()],
        )
        .await
        .unwrap();
        assert_eq!(boot.active, ["provide"]);
        boot.runtime.shutdown().await;
    }

    #[tokio::test]
    async fn disabled_required_entries_do_not_fail_startup() {
        let registry = legacy_registry();
        let boot = activate(
            vec![json!({"id":"webserver", "name":"@deepseek-ai/dsh-web", "disabled":true})],
            &registry,
            Arc::new(LegacyBridge),
            EvalScope::default(),
            &["webserver".into()],
        )
        .await
        .unwrap();
        assert!(boot.active.is_empty());
        assert!(boot.legacy_escapes.is_empty());
        boot.runtime.shutdown().await;
    }

    #[tokio::test]
    async fn enabled_required_entries_still_fail_startup() {
        let registry = legacy_registry();
        let error = activate(
            vec![json!({"id":"webserver", "name":"@deepseek-ai/dsh-web", "inject":["missing-service"]})],
            &registry,
            Arc::new(LegacyBridge),
            EvalScope::default(),
            &["webserver".into()],
        )
        .await;
        let error = match error {
            Err(error) => error,
            Ok(_) => panic!("enabled required entry that never activates must reject boot"),
        };
        assert!(error.to_string().contains("webserver"));
    }

    #[tokio::test]
    async fn failed_legacy_mount_is_no_escape() {
        struct RejectingBridge;

        #[async_trait]
        impl dsh_cordis::js_bridge::JsBridge for RejectingBridge {
            fn backend_name(&self) -> &'static str {
                "rejecting-test"
            }

            async fn eval_expression(
                &self,
                _: &str,
                _: &EvalScope,
            ) -> Result<dsh_cordis::js_bridge::EvalValue, dsh_cordis::js_bridge::JsBridgeError>
            {
                Ok(dsh_cordis::js_bridge::EvalValue::Value(json!(true)))
            }

            async fn inspect_plugin(
                &self,
                specifier: &str,
                _: Option<&str>,
            ) -> Result<dsh_cordis::js_bridge::JsPluginMetadata, dsh_cordis::js_bridge::JsBridgeError>
            {
                Ok(dsh_cordis::js_bridge::JsPluginMetadata {
                    specifier: specifier.to_owned(),
                    resolved_name: specifier.to_owned(),
                    declared_inject: Vec::new(),
                    has_default_export: false,
                })
            }

            async fn activate_plugin(
                &self,
                _: &dsh_cordis::js_bridge::JsPluginSpec,
                _: &EvalScope,
            ) -> Result<dsh_cordis::js_bridge::JsActivation, dsh_cordis::js_bridge::JsBridgeError>
            {
                Err(dsh_cordis::js_bridge::JsBridgeError::PluginApply {
                    plugin_id: "x".into(),
                    specifier: "x".into(),
                    message: "boom".into(),
                    stack: None,
                })
            }

            async fn dispose_plugin(
                &self,
                _: &str,
            ) -> Result<dsh_cordis::js_bridge::JsDisposeReport, dsh_cordis::js_bridge::JsBridgeError>
            {
                Ok(dsh_cordis::js_bridge::JsDisposeReport::default())
            }

            async fn shutdown(&self) -> Result<(), dsh_cordis::js_bridge::JsBridgeError> {
                Ok(())
            }
        }

        let registry = legacy_registry();
        let boot = activate(
            vec![json!({"id":"legacy", "name":"@deepseek-ai/dsh-one"})],
            &registry,
            Arc::new(RejectingBridge),
            EvalScope::default(),
            &[],
        )
        .await
        .unwrap();
        assert!(boot.active.is_empty());
        assert!(boot.legacy_escapes.is_empty());
        assert_eq!(boot.warnings[0].id, "legacy");
        boot.runtime.shutdown().await;
    }
}
