//! Composition-root glue between the native Host process and the migrated
//! Cordis profile boot stack.
//!
//! Oracle: `apps/cli/src/profile-boot.ts` and `apps/desktop-host/src/index.ts`.
//! This module deliberately owns no plugin behavior. It resolves launch facts,
//! composes the profile patch layers in oracle order, supplies launcher-owned
//! services, activates the tree through the canonical loader, and keeps the
//! booted runtime alive for exactly the Host lifetime.

pub use dsh_app_cli::profile_resolution::install_anchor;
use dsh_app_cli::profile_resolution::{ProfileResolution, prepare_profile_resolution};
use dsh_boot_app_boot::units::u093a::{
    self as app_boot, Booted, ComposeProfile, Composition, LaunchEnvironment,
    Platform, Registry, boot_with, compose_profile, embedded_bundle_patches,
    environment, load_overlay_patches, required_startup_entry_ids,
    subagent_service::NativeSubagentService,
};
use dsh_boot_cmdline::units::u100a::{AppExit, AppReady, Launcher};
use dsh_boot_plugin_manager::units::u094b::manager::{
    PluginManagerNativeFactory, PluginManagerProfileContext, PluginManagerProfileContextProvider,
};
use dsh_boot_plugin_manager::units::u094c::tools::PluginManagerToolNativeFactory;
use dsh_cordis::js_bridge::{
    EvalScope, JsBridge, JsCompatFacade, NodeJsBridge,
};
#[cfg(test)]
use dsh_cordis::js_bridge::NodeJsBridgeConfig;
use dsh_core_agent::LiveAgentRegistry;
use dsh_credentials_credentials::units::u007a::{CredentialKey, CredentialProvider, CredentialRef};
use dsh_interaction_user_approval::units::u009c::{ApprovalService, JsApprovalBridgeHandler};
use dsh_llm_llm_pi_ai::units::u084a::auth::HarnessCredentialService;
use dsh_prelude::anyhow::{Context as _, Result, anyhow, ensure};
use dsh_vendor_include::units::u102a as include;
use std::{
    collections::{BTreeSet, HashMap},
    path::{Path, PathBuf},
    sync::Arc,
};
use tokio::sync::watch;

/// Root config content written before activation. The composed tree is patch
/// layers over this intentionally empty root, as in `profile-boot.ts`.
const PROFILE_ROOT_CONFIG: &str = "# dsh profile root — an empty entry list. The tree is composed as patches:\n# each bundle in package.json's dsh.profile.bundles, then cordis.patch.yml, then any\n# --patch overlays. Edit cordis.patch.yml, not this file.\n[]\n";

/// Inputs every Host surface must freeze before profile evaluation.
#[derive(Debug, Clone)]
pub struct RuntimeBootOptions {
    pub args: Vec<String>,
    pub cwd: PathBuf,
    pub home: PathBuf,
    /// Directory containing the installation's `node_modules` (or itself in a
    /// development checkout). Package resolution remains immutable for the run.
    pub install_directory: PathBuf,
    /// Explicit `--patch` overlays in argv order.
    pub overlays: Vec<PathBuf>,
    /// Required entry ids. `None` uses the app-boot startup policy.
    pub required_entries: Option<Vec<String>>,
    /// A profile directory supplied directly by the embedding application.
    /// Desktop uses this for its project profile; CLI named profiles use `None`.
    pub profile_directory: Option<PathBuf>,
    pub profile_name: String,
}

/// Permission-preset facts committed by the composed profile before activation consumes it.
#[derive(Debug, Clone)]
pub struct PermissionPresetComposition {
    pub config: serde_json::Value,
    pub shell_sandbox_mode: Option<String>,
    pub approval_default_policy: Option<String>,
}

pub struct RuntimeBoot {
    pub booted: Booted,
    pub warnings: Vec<String>,
    pub inventory: Vec<app_boot::CompositionInventoryRow>,
    pub boot_diff: Vec<app_boot::BootDiffRow>,
    /// Composed `dsh-permission-presets` service facts when the profile declares it.
    pub permission_presets: Option<PermissionPresetComposition>,
    ready: Arc<AppReady>,
    exit_requests: watch::Receiver<Option<u8>>,
}

impl RuntimeBoot {
    /// Launcher-owned readiness, committed only after the transport is bound.
    pub fn mark_transport_ready(&self) {
        self.ready.settle(true);
    }

    pub fn mark_transport_failed(&self) {
        self.ready.settle(false);
    }

    /// Exit requested by a mounted application plugin, if any.
    pub fn exit_events(&self) -> watch::Receiver<Option<u8>> {
        self.exit_requests.clone()
    }

    /// Emit the activation diff summary used to audit native composition coverage.
    pub fn log_composition_diff(&self) {
        let mut native = 0usize;
        let mut groups = 0usize;
        let mut intentional_legacy = 0usize;
        let mut unexpected_legacy = 0usize;
        let mut inactive = 0usize;
        for row in &self.boot_diff {
            match row.actual {
                app_boot::BootDiffResolution::NativeFactory => native += 1,
                app_boot::BootDiffResolution::DeclarativeGroup => groups += 1,
                app_boot::BootDiffResolution::IntentionalLegacy => intentional_legacy += 1,
                app_boot::BootDiffResolution::UnexpectedLegacy => unexpected_legacy += 1,
                app_boot::BootDiffResolution::Inactive => inactive += 1,
            }
        }
        tracing::info!(
            composed_rows = self.inventory.len(),
            native,
            groups,
            intentional_legacy,
            unexpected_legacy,
            inactive,
            "profile composition activation diff"
        );
    }

    pub async fn shutdown(self) {
        self.booted.runtime.shutdown().await;
    }
}

/// Exact legacy escape diagnostics in activation order. `activations` only
/// contains successfully mounted rows, so failed or disabled entries cannot be
/// misreported as running JavaScript.
fn legacy_escape_reports(activations: &[app_boot::ActivationRecord]) -> Vec<String> {
    activations
        .iter()
        .filter_map(|activation| {
            if let app_boot::ActivationKind::Legacy { specifier, .. } = &activation.kind {
                Some(format!(
                    "dsh: plugin {} ({}) has no native implementation; running legacy module {}",
                    activation.id, activation.name, specifier
                ))
            } else {
                None
            }
        })
        .collect()
}

fn user_home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("USERPROFILE").map(PathBuf::from))
        .unwrap_or_else(std::env::temp_dir)
}

/// Resolve the Harness home with the same precedence as `resolveDshHome`:
/// explicit value, inherited `DSH_HOME`, then `~/.dsh`.
pub fn harness_home(explicit: Option<&str>) -> Result<PathBuf> {
    let inherited = std::env::var("DSH_HOME").ok();
    app_boot::resolve_home(explicit, inherited.as_deref(), &user_home()).map_err(Into::into)
}

/// Best-effort installation root discovery for source and packaged launches.
/// Explicit environment wins; otherwise ancestors of the executable and cwd are
/// inspected for the package runtime. The compile-time checkout is only a
/// development fallback.
pub fn discover_install_directory() -> PathBuf {
    for name in ["DSH_RUNTIME_DIR", "DSH_INSTALL_DIR"] {
        if let Some(path) = std::env::var_os(name).filter(|value| !value.is_empty()) {
            return PathBuf::from(path);
        }
    }
    let has_runtime = |anchor: &Path| {
        anchor
            .join("node_modules/@deepseek-ai/dsh/package.json")
            .is_file()
            || anchor.join("apps/cli/package.json").is_file()
            || anchor.join("package.json").is_file()
    };
    for seed in [
        std::env::current_exe()
            .ok()
            .and_then(|path| path.parent().map(Path::to_path_buf)),
        std::env::current_dir().ok(),
    ]
    .into_iter()
    .flatten()
    {
        if let Some(found) = seed.ancestors().find(|ancestor| has_runtime(ancestor)) {
            return found.to_path_buf();
        }
    }
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(3)
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf()
}

fn compose_directory_profile(
    dir: &Path,
    install_anchor: &Path,
    home: &Path,
    overlays: &[PathBuf],
    cwd: &Path,
) -> Result<Composition> {
    let profile = app_boot::profile::load_profile_directory("dsh", dir, install_anchor, true)
        .map_err(|message| anyhow!(message))?;
    let manifest =
        app_boot::read_profile_manifest("dsh", dir).map_err(|message| anyhow!(message))?;
    std::fs::write(profile.dir.join("cordis.yml"), PROFILE_ROOT_CONFIG)
        .with_context(|| format!("write {}", profile.dir.join("cordis.yml").display()))?;

    let mut labels = Vec::new();
    let mut patches = Vec::new();
    let mut push = |label: String, values: Vec<dsh_prelude::serde_json::Value>| {
        labels.extend(std::iter::repeat_n(label, values.len()));
        patches.extend(values);
    };
    let mut layers = profile
        .layers
        .iter()
        .map(|layer| (layer.package_name.clone(), layer.patches.clone()))
        .collect::<HashMap<_, _>>();
    for bundle in manifest.bundles() {
        if let Some(data) = embedded_bundle_patches(&bundle) {
            layers.remove(&bundle);
            for (file, content) in data {
                let path = install_anchor.join(&bundle).join(file);
                push(bundle.clone(), include::parse_patch(content, &path)?);
            }
        } else if let Some(values) = layers.remove(&bundle) {
            push(bundle, values);
        } else {
            eprintln!(
                "dsh: skipping profile bundle {}: package is not installed and no native embedded bundle exists",
                dsh_prelude::serde_json::to_string(&bundle).unwrap_or_default()
            );
        }
    }
    push(
        profile.patch_path.display().to_string(),
        profile.patches.clone(),
    );
    let home_patch = home.join(app_boot::PROFILE_PATCH_FILENAME);
    if home_patch.try_exists()? {
        push(
            home_patch.display().to_string(),
            load_overlay_patches("dsh", &home_patch).map_err(|message| anyhow!(message))?,
        );
    }
    for overlay in overlays {
        let path = cwd.join(overlay);
        push(
            path.display().to_string(),
            include::read_patch(&path, false)?,
        );
    }
    let mut warnings = Vec::new();
    let tree = include::compose(Vec::new(), patches, |index, message| {
        if let Some(label) = labels.get(index) {
            warnings.push(format!("{label}: {message}"));
        } else {
            warnings.push(message);
        }
    })?;
    Ok(Composition {
        name: profile.name,
        directory: profile.dir,
        tree,
        layers: Vec::new(),
        warnings,
        skipped_bundles: profile
            .skipped_bundles
            .into_iter()
            .filter(|skipped| embedded_bundle_patches(&skipped.package_name).is_none())
            .map(|skipped| app_boot::SkippedBundle {
                package_name: skipped.package_name,
                reason: skipped.reason,
            })
            .collect(),
    })
}

fn compose(options: &RuntimeBootOptions) -> Result<Composition> {
    if let Some(directory) = &options.profile_directory {
        return compose_directory_profile(
            directory,
            &install_anchor(&options.install_directory),
            &options.home,
            &options.overlays,
            &options.cwd,
        );
    }
    let composition = compose_profile(ComposeProfile {
        name: &options.profile_name,
        home: &options.home,
        install_directory: &options.install_directory,
        cwd: &options.cwd,
        overlays: &options.overlays,
        default_only: false,
        platform: Platform::current(),
        admission: None,
    })?;
    std::fs::write(
        composition.directory.join("cordis.yml"),
        PROFILE_ROOT_CONFIG,
    )
    .with_context(|| {
        format!(
            "write {}",
            composition.directory.join("cordis.yml").display()
        )
    })?;
    for skipped in &composition.skipped_bundles {
        eprintln!(
            "dsh: skipping profile bundle {}: {}",
            serde_json::to_string(&skipped.package_name).unwrap_or_default(),
            skipped.reason
        );
    }
    Ok(composition)
}

fn active_row<'a>(composition: &'a Composition, name: &str) -> Option<&'a serde_json::Value> {
    composition.tree.entries.iter().rev().find(|row| {
        row.get("name").and_then(serde_json::Value::as_str) == Some(name)
            && row.get("disabled") != Some(&serde_json::Value::Bool(true))
    })
}

async fn row_config_string(
    composition: &Composition,
    facade: &JsCompatFacade,
    scope: &EvalScope,
    name: &str,
    key: &str,
) -> Result<Option<String>> {
    let Some(value) = active_row(composition, name)
        .and_then(|row| row.get("config"))
        .and_then(|config| config.get(key))
    else {
        return Ok(None);
    };
    match facade.interpolate_value(value, scope).await? {
        serde_json::Value::String(value) => Ok(Some(value)),
        serde_json::Value::Null => Ok(None),
        value => Err(anyhow!(
            "composed {name} config {key} must evaluate to a string, got {value}"
        )),
    }
}

fn permission_preset_config(composition: &Composition) -> Option<serde_json::Value> {
    Some(
        active_row(composition, "@deepseek-ai/dsh-permission-presets")?
            .get("config")
            .cloned()
            .unwrap_or_else(|| serde_json::json!({})),
    )
}

async fn permission_preset_composition(
    composition: &Composition,
    facade: &JsCompatFacade,
    scope: &EvalScope,
) -> Result<Option<PermissionPresetComposition>> {
    let Some(raw_config) = permission_preset_config(composition) else {
        return Ok(None);
    };
    Ok(Some(PermissionPresetComposition {
        config: facade.interpolate_value(&raw_config, scope).await?,
        shell_sandbox_mode: row_config_string(
            composition,
            facade,
            scope,
            "@deepseek-ai/dsh-sandbox-policy",
            "mode",
        )
        .await?,
        approval_default_policy: row_config_string(
            composition,
            facade,
            scope,
            "@deepseek-ai/dsh-user-approval",
            "policy",
        )
        .await?,
    }))
}

fn launch_environment(options: &RuntimeBootOptions) -> Result<(LaunchEnvironment, Vec<String>)> {
    let mut warnings = Vec::new();
    let environment = environment(&options.cwd, &options.home, std::env::vars(), |warning| {
        warnings.push(warning)
    })?;
    Ok((environment, warnings))
}

/// Generate the Node ESM resolution hook for the immutable runtime package
/// table. Node cannot intercept ancestor `node_modules` lookup from inside the
/// worker itself, so the worker is launched with this loader; oracle runtime
/// interception then applies to nested bare imports as well as entrypoints.
#[cfg(test)]
fn bridge() -> Arc<NodeJsBridge> {
    let mut config = NodeJsBridgeConfig::default();
    if let Some(node) = std::env::var_os("DSH_NODE_EXECUTABLE").filter(|value| !value.is_empty()) {
        config.node_bin = PathBuf::from(node);
    }
    Arc::new(NodeJsBridge::new(config))
}

/// Compose and activate one profile. Startup failure is loud and the partially
/// mounted tree is unwound by the loader before this returns an error.
pub async fn boot_profile(options: RuntimeBootOptions) -> Result<RuntimeBoot> {
    ensure!(
        !options.profile_name.is_empty(),
        "profile boot requires a profile name"
    );
    tracing::info!(profile = %options.profile_name, "profile boot: composing entries");
    let composition = compose(&options)?;
    tracing::info!(
        profile = %options.profile_name,
        entries = composition.tree.entries.len(),
        "profile boot: composition settled"
    );
    let (environment, mut warnings) = launch_environment(&options)?;
    let scope = EvalScope {
        env: environment.values(),
        cwd: Some(options.cwd.clone()),
        dsh_home: Some(options.home.clone()),
        ..EvalScope::default()
    }
    .with_service(
        "profileContext",
        serde_json::json!({
            "name": composition.name.clone(),
            "dir": composition.directory.clone(),
        }),
    );
    warnings.extend(composition.warnings.iter().cloned());

    let mut registry = Registry::default();
    app_boot::register_builtin_factories(&mut registry);
    registry.register_default(
        "@deepseek-ai/dsh-plugin-manager",
        Arc::new(PluginManagerNativeFactory::default()),
    );
    registry.register_default(
        "@deepseek-ai/dsh-plugin-manager/tools",
        Arc::new(PluginManagerToolNativeFactory::default()),
    );
    let inventory = app_boot::inventory_composition(&composition, &registry);
    let ProfileResolution {
        profile: resolution_profile,
        resolution,
        bridge: node_bridge,
    } = prepare_profile_resolution(
        &composition,
        &options.install_directory,
        &options.home,
        &mut registry,
    )?;
    let plugin_packages = dsh_boot_app_boot::units::u093d::PluginPackagesPlugin::new(
        dsh_boot_app_boot::units::u093d::PluginPackagesConfig {
            resolution: Some(resolution),
        },
    );
    let bridge: Arc<dyn JsBridge> = node_bridge.clone();
    let facade = JsCompatFacade::new(bridge.clone());
    let permission_presets = permission_preset_composition(&composition, &facade, &scope).await?;
    let install_anchor = install_anchor(&options.install_directory);

    let (exit_sender, exit_requests) = watch::channel(None::<u8>);
    let exit = Arc::new(AppExit(Arc::new(move |code| {
        exit_sender.send_replace(Some(code));
    })));
    let ready = Arc::new(AppReady::default());
    let launcher = Launcher {
        args: options.args.clone(),
        exit,
        ready: Some(ready.clone()),
    };
    let required = options.required_entries.unwrap_or_else(|| {
        required_startup_entry_ids()
            .into_iter()
            .map(str::to_owned)
            .collect()
    });
    let profile_context_provider = PluginManagerProfileContextProvider {
        context: PluginManagerProfileContext {
            name: options.profile_name.clone(),
            dir: composition.directory.clone(),
            patch_path: resolution_profile.patch_path.clone(),
            install_anchor: install_anchor.clone(),
            started_bundles: resolution_profile
                .layers
                .iter()
                .map(|layer| layer.package_name.clone())
                .collect(),
            cwd: options.cwd.clone(),
            home: options.home.clone(),
            overlay_paths: options
                .overlays
                .iter()
                .map(|path| options.cwd.join(path))
                .collect(),
            telemetry_disabled_env: std::env::var("DSH_TELEMETRY_DISABLED").ok(),
        },
    };
    tracing::info!(
        required_entries = required.len(),
        "profile boot: activation started"
    );
    let booted = boot_with(
        composition,
        &registry,
        bridge,
        &environment,
        &options.cwd,
        &options.home,
        &required,
        &[&plugin_packages, &launcher, &profile_context_provider],
    )
    .await;
    let booted = match booted {
        Ok(booted) => {
            tracing::info!(
                active = booted.active.len(),
                warnings = booted.warnings.len(),
                "profile boot: activation settled"
            );
            booted
        }
        Err(error) => {
            tracing::error!(error = %error, "profile boot: activation failed");
            ready.settle(false);
            return Err(error);
        }
    };
    // Composition-stage diagnostics go to stderr like the skipped-bundle report.
    for report in legacy_escape_reports(&booted.activations) {
        eprintln!("{report}");
    }
    let unadmitted_legacy = booted
        .activations
        .iter()
        .filter(|activation| {
            matches!(activation.kind, app_boot::ActivationKind::Legacy { .. })
                && activation.name.starts_with("@deepseek-ai/")
                && app_boot::legacy_admission(&activation.name).is_none()
        })
        .map(|activation| format!("{} ({})", activation.id, activation.name))
        .collect::<Vec<_>>();
    ensure!(
        unadmitted_legacy.is_empty(),
        "first-party production rows resolved through Node without an explicit compatibility admission: {}",
        unadmitted_legacy.join(", ")
    );
    if let (Some(approval), Some(agents)) = (
        booted.runtime.get::<ApprovalService>("approval"),
        booted.runtime.get::<LiveAgentRegistry>("agents"),
    ) {
        node_bridge.set_approval_handler(Some(Arc::new(JsApprovalBridgeHandler::new(
            approval,
            (*agents).clone(),
        ))));
    }
    if let (Some(agents), Some(subagents), Some(credentials)) = (
        booted.runtime.get::<LiveAgentRegistry>("agents"),
        booted
            .runtime
            .get::<NativeSubagentService>("subagents.runtime"),
        booted
            .runtime
            .get::<HarnessCredentialService>("credentials"),
    ) {
        install_agent_plane_bridge(&node_bridge, (*agents).clone(), subagents, credentials);
    }
    warnings.extend(
        booted
            .warnings
            .iter()
            .map(|warning| format!("{}: {}", warning.id, warning.message)),
    );
    let boot_diff = app_boot::boot_diff(&inventory, &booted.activations);
    Ok(RuntimeBoot {
        booted,
        warnings,
        inventory,
        boot_diff,
        permission_presets,
        ready,
        exit_requests,
    })
}

/// Mirrorable facts for one live agent. `parentSessionId`/`cwd` are the
/// session-header facts plugin code reads synchronously in the oracle.
fn agent_facts(agent: &Arc<dsh_core_agent::Agent>) -> dsh_prelude::serde_json::Value {
    let header = agent.header();
    dsh_prelude::serde_json::json!({
        "id": agent.id().to_string(),
        "scopeKey": agent.scope_key().id().to_string(),
        "parentSessionId": header.parent_session.map(|id| id.to_string()),
        "cwd": header.cwd,
        "isSubagent": agent.is_subagent(),
    })
}

fn agent_roster_facts(registry: &LiveAgentRegistry) -> Vec<dsh_prelude::serde_json::Value> {
    registry.list().iter().map(agent_facts).collect()
}

/// Native owner of the worker's agent-plane and subagent-plane projection
/// operations. Every operation re-resolves exact live identity facts against
/// the canonical registries, so a serialized worker reference carries
/// authority only while the oracle's exact-live rule would.
struct JsAgentPlaneServiceHandler {
    agents: LiveAgentRegistry,
    subagents: Arc<NativeSubagentService>,
    credentials: Arc<HarnessCredentialService>,
}

fn param_str<'a>(params: &'a dsh_prelude::serde_json::Value, key: &str) -> Option<&'a str> {
    params
        .get(key)
        .and_then(dsh_prelude::serde_json::Value::as_str)
}

#[dsh_prelude::async_trait]
impl dsh_cordis::js_bridge::JsHostServiceHandler for JsAgentPlaneServiceHandler {
    async fn call(
        &self,
        service: &str,
        params: dsh_prelude::serde_json::Value,
    ) -> Result<Option<dsh_prelude::serde_json::Value>, String> {
        use dsh_prelude::serde_json::{Value, json};
        if service == "mirror/snapshot" {
            return Ok(Some(json!({
                "agents": agent_roster_facts(&self.agents),
                "subagents": self.subagents.mirror_snapshot(),
            })));
        }
        if service.strip_prefix("credentials/").is_some() {
            return self.call_credentials(service, params).await;
        }
        let Some(method) = service.strip_prefix("subagents/") else {
            return self.call_agents(service, params).await;
        };
        let result: Value = match method {
            "startActivation" => {
                let spec = params.get("spec").cloned().unwrap_or(Value::Null);
                let parent_id = spec
                    .get("parent")
                    .and_then(|parent| parent.get("id"))
                    .and_then(Value::as_str)
                    .ok_or_else(|| {
                        "subagent creation requires the exact live parent agent".to_owned()
                    })?;
                let parent = self.subagents.exact_live_by_id(parent_id)?;
                self.subagents.start_activation(parent, spec).await?
            }
            "sendMessage" | "deliverToMember" => {
                let sender_id = param_str(&params, "senderId")
                    .or_else(|| param_str(&params, "rootId"))
                    .ok_or_else(|| "subagent message requires a live sender".to_owned())?;
                let target_id = param_str(&params, "targetId")
                    .or_else(|| param_str(&params, "childId"))
                    .ok_or_else(|| "subagent message requires a target".to_owned())?;
                let sender = self.subagents.exact_live_by_id(sender_id)?;
                let message_id = self.subagents.send_message(
                    sender,
                    target_id,
                    params.get("content").cloned().unwrap_or(Value::Null),
                )?;
                json!({ "messageId": message_id })
            }
            "interrupt" => {
                let target_id = param_str(&params, "targetId")
                    .ok_or_else(|| "subagent interrupt requires a target".to_owned())?;
                self.subagents.interrupt(target_id)?;
                Value::Null
            }
            "disposeMember" => {
                let child_id = param_str(&params, "childId")
                    .ok_or_else(|| "subagent disposal requires a child id".to_owned())?;
                self.subagents.dispose_member(child_id)?;
                Value::Null
            }
            "drainDescendants" => {
                let parent_ids = params
                    .get("parentIds")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                for parent_id in parent_ids.iter().filter_map(Value::as_str) {
                    let parent = self.subagents.exact_live_by_id(parent_id)?;
                    self.subagents.drain_descendants(parent).await?;
                }
                Value::Null
            }
            "drainChildren" => {
                let parent_id = param_str(&params, "parentId")
                    .ok_or_else(|| "subagent drain requires a parent".to_owned())?;
                let ids = params
                    .get("childIds")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default()
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect::<Vec<_>>();
                let parent = self.subagents.exact_live_by_id(parent_id)?;
                self.subagents.drain_children(parent, &ids).await?;
                Value::Null
            }
            "waitForTreeWork" => {
                let root_id = param_str(&params, "rootId")
                    .ok_or_else(|| "subagent tree work requires a root".to_owned())?;
                let root = self.subagents.exact_live_by_id(root_id)?;
                let joined = self.subagents.join_tree_work(&root).await?;
                json!(joined)
            }
            "activationResult" => {
                let child_id = param_str(&params, "childId")
                    .ok_or_else(|| "subagent result requires a child id".to_owned())?;
                self.subagents.activation_result(child_id).await?
            }
            "prompt" => {
                let request = params.get("request").cloned().unwrap_or(Value::Null);
                let parent_id = request
                    .get("parent")
                    .and_then(|parent| parent.get("id"))
                    .and_then(Value::as_str)
                    .or_else(|| param_str(&request, "parentId"))
                    .ok_or_else(|| {
                        "subagent prompt requires the exact live parent agent".to_owned()
                    })?;
                let target_id = param_str(&request, "childId")
                    .or_else(|| param_str(&request, "targetId"))
                    .ok_or_else(|| "subagent prompt requires a target".to_owned())?;
                let parent = self.subagents.exact_live_by_id(parent_id)?;
                let content = request.get("content").cloned().unwrap_or(Value::Null);
                let message_id = self.subagents.send_message(parent, target_id, content)?;
                json!({ "messageId": message_id })
            }
            _ => return Ok(None),
        };
        Ok(Some(result))
    }
}

impl JsAgentPlaneServiceHandler {
    async fn call_credentials(
        &self,
        service: &str,
        params: dsh_prelude::serde_json::Value,
    ) -> Result<Option<dsh_prelude::serde_json::Value>, String> {
        use dsh_prelude::serde_json::Value;
        let provider: &Arc<dyn CredentialProvider> = &self.credentials.0;
        let credential_ref = || {
            let raw = param_str(&params, "ref")
                .ok_or_else(|| "credential operation requires a reference".to_owned())?;
            CredentialRef::new(raw).map_err(|error| error.to_string())
        };
        let credential_key = || {
            let raw = param_str(&params, "key")
                .ok_or_else(|| "credential record operation requires a key".to_owned())?;
            CredentialKey::parse(raw).map_err(|error| error.to_string())
        };
        let result: Value = match service.strip_prefix("credentials/").unwrap_or("") {
            "resolve" => {
                let reference = credential_ref()?;
                dsh_prelude::serde_json::to_value(
                    provider
                        .resolve(&reference)
                        .await
                        .map_err(|error| error.message)?,
                )
                .map_err(|error| error.to_string())?
            }
            "describe" => {
                let reference = credential_ref()?;
                dsh_prelude::serde_json::to_value(
                    provider
                        .describe(&reference)
                        .await
                        .map_err(|error| error.message)?,
                )
                .map_err(|error| error.to_string())?
            }
            "set" => {
                let reference = credential_ref()?;
                let value = param_str(&params, "value")
                    .ok_or_else(|| "credential set requires a value".to_owned())?;
                provider
                    .set(&reference, value)
                    .await
                    .map_err(|error| error.message)?;
                Value::Null
            }
            "unset" => {
                let reference = credential_ref()?;
                provider
                    .unset(&reference)
                    .await
                    .map_err(|error| error.message)?;
                Value::Null
            }
            "readRecord" => {
                let key = credential_key()?;
                dsh_prelude::serde_json::to_value(
                    provider
                        .read_record(&key)
                        .await
                        .map_err(|error| error.message)?,
                )
                .map_err(|error| error.to_string())?
            }
            "describeRecord" => {
                let key = credential_key()?;
                dsh_prelude::serde_json::to_value(
                    provider
                        .describe_record(&key)
                        .await
                        .map_err(|error| error.message)?,
                )
                .map_err(|error| error.to_string())?
            }
            "listRecords" => dsh_prelude::serde_json::to_value(
                provider
                    .list_records()
                    .await
                    .map_err(|error| error.message)?,
            )
            .map_err(|error| error.to_string())?,
            "deleteRecord" => {
                let key = credential_key()?;
                provider
                    .delete_record(&key)
                    .await
                    .map_err(|error| error.message)?;
                Value::Null
            }
            _ => return Ok(None),
        };
        Ok(Some(result))
    }

    async fn call_agents(
        &self,
        service: &str,
        params: dsh_prelude::serde_json::Value,
    ) -> Result<Option<dsh_prelude::serde_json::Value>, String> {
        use dsh_prelude::serde_json::Value;
        let Some(method) = service.strip_prefix("agents/") else {
            return Ok(None);
        };
        match method {
            "resolveToolAgent" => {
                let Some(agent_id) = param_str(&params, "agentId") else {
                    return Ok(Some(Value::Null));
                };
                let Some(scope_key) = param_str(&params, "scopeKey") else {
                    return Ok(Some(Value::Null));
                };
                let agent = self
                    .agents
                    .get(&dsh_core::ids::SessionId::from(agent_id.to_owned()))
                    .filter(|agent| {
                        !agent.is_disposed() && agent.scope_key().id().to_string() == scope_key
                    });
                Ok(Some(agent.as_ref().map(agent_facts).unwrap_or(Value::Null)))
            }
            "message" => {
                let agent_id = param_str(&params, "agentId")
                    .ok_or_else(|| "agent message requires a live agent".to_owned())?;
                let agent = self
                    .agents
                    .get(&dsh_core::ids::SessionId::from(agent_id.to_owned()))
                    .ok_or_else(|| "agent message requires the exact live agent".to_owned())?;
                let message_value = params.get("message").cloned().unwrap_or(Value::Null);
                let message = dsh_core_agent::UserMessage::from_value(message_value)
                    .map_err(|error| error.to_string())?;
                match param_str(&params, "kind").unwrap_or("followup") {
                    "steer" => agent.steer(message).map_err(|error| error.to_string())?,
                    "inject" => agent.inject(message).map_err(|error| error.to_string())?,
                    _ => agent.followup(message).map_err(|error| error.to_string())?,
                }
                Ok(Some(Value::Null))
            }
            "whenIdle" => {
                let agent_id = param_str(&params, "agentId")
                    .ok_or_else(|| "agent idle observation requires a live agent".to_owned())?;
                let agent = self
                    .agents
                    .get(&dsh_core::ids::SessionId::from(agent_id.to_owned()))
                    .ok_or_else(|| {
                        "agent idle observation requires the exact live agent".to_owned()
                    })?;
                agent.when_idle().await;
                Ok(Some(Value::Null))
            }
            _ => Ok(None),
        }
    }
}

/// Install the agent-plane bridge owner and mirror maintenance: worker
/// projections pull one hydration snapshot per activation scope and receive a
/// full replacement snapshot on every canonical registry mutation.
fn install_agent_plane_bridge(
    node_bridge: &Arc<NodeJsBridge>,
    agents: LiveAgentRegistry,
    subagents: Arc<NativeSubagentService>,
    credentials: Arc<HarnessCredentialService>,
) {
    node_bridge.set_host_service_handler(Some(Arc::new(JsAgentPlaneServiceHandler {
        agents: agents.clone(),
        subagents: subagents.clone(),
        credentials,
    })));
    let initial_agents = agent_roster_facts(&agents);
    let initial_subagents = subagents.mirror_snapshot();
    let bridge = node_bridge.clone();
    tokio::spawn(async move {
        bridge
            .push_event(
                "agents/snapshot",
                dsh_prelude::serde_json::json!(initial_agents),
            )
            .await;
        bridge
            .push_event("subagents/snapshot", initial_subagents)
            .await;
    });
    let bridge = node_bridge.clone();
    let registry = agents.clone();
    agents.observe_lifecycle(move |_agent, _edge| {
        let bridge = bridge.clone();
        let registry = registry.clone();
        tokio::spawn(async move {
            let roster = agent_roster_facts(&registry);
            bridge
                .push_event("agents/snapshot", dsh_prelude::serde_json::json!(roster))
                .await;
        });
    });
    let bridge = node_bridge.clone();
    let service = subagents.clone();
    subagents.observe_mutations(move || {
        let bridge = bridge.clone();
        let service = service.clone();
        tokio::spawn(async move {
            bridge
                .push_event("subagents/snapshot", service.mirror_snapshot())
                .await;
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_cordis::js_bridge::JsServiceValue;

    #[test]
    fn managed_package_resolution_applies_to_profile_require_and_import() {
        let root =
            std::env::temp_dir().join(format!("dsh-runtime-resolve-test-{}", uuid::Uuid::new_v4()));
        let profiles_dir = root.join("profiles");
        let profile = profiles_dir.join("desktop");
        let name = "@deepseek-ai/managed-fixture";
        let package = root.join("payload/node_modules").join(name);
        std::fs::create_dir_all(&profile).unwrap();
        std::fs::create_dir_all(&package).unwrap();
        std::fs::write(
            package.join("package.json"),
            r#"{"name":"@deepseek-ai/managed-fixture","exports":{"./package.json":"./package.json"}}"#,
        )
        .unwrap();
        let mut resolution = app_boot::RuntimeResolution {
            profiles_dir,
            profile_dir: Some(profile.clone()),
            local_package_names: vec![],
            entries: vec![],
            linked_roots: vec![],
        };
        dsh_app_cli::profile_resolution::overlay_materialized_payload(&mut resolution, &root, &[(name.into(), package, None)]);
        let loader = dsh_app_cli::profile_resolution::write_resolution_loader(&root, &resolution).unwrap();
        let output = std::process::Command::new("node")
            .current_dir(profile)
            .args(["--import"])
            .arg(loader)
            .args([
                "--input-type=module",
                "-e",
                r#"import { createRequire } from 'node:module';
                   import assert from 'node:assert/strict';
                   import { realpathSync } from 'node:fs';
                   import { fileURLToPath } from 'node:url';
                   const name = '@deepseek-ai/managed-fixture/package.json';
                   const resolved = createRequire(import.meta.url).resolve(name);
                   assert.ok(resolved.endsWith('/payload/node_modules/' + name));
                   assert.equal(realpathSync(fileURLToPath(import.meta.resolve(name))), realpathSync(resolved));"#,
            ])
            .output()
            .unwrap();
        std::fs::remove_dir_all(root).unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    #[tokio::test]
    async fn profile_context_provider_publishes_oracle_json() {
        let mut runtime = dsh_cordis::Runtime::new();
        let provider = PluginManagerProfileContextProvider {
            context: PluginManagerProfileContext {
                name: "desktop".into(),
                dir: PathBuf::from("/profile"),
                patch_path: PathBuf::from("/profile/cordis.patch.yml"),
                install_anchor: PathBuf::from("/install"),
                started_bundles: vec!["@deepseek-ai/dsh-base".into()],
                cwd: PathBuf::from("/work"),
                home: PathBuf::from("/home"),
                overlay_paths: vec![PathBuf::from("/work/overlay.yml")],
                telemetry_disabled_env: Some("1".into()),
            },
        };
        runtime.mount(&provider).await.unwrap();
        let value = runtime
            .get::<JsServiceValue>("profileContext")
            .expect("profileContext service");
        assert_eq!(
            value.0,
            dsh_prelude::serde_json::json!({
                "name": "desktop",
                "dir": "/profile",
                "patchPath": "/profile/cordis.patch.yml",
                "installAnchor": "/install",
                "startedBundles": ["@deepseek-ai/dsh-base"],
                "cwd": "/work",
                "home": "/home",
                "overlayPaths": ["/work/overlay.yml"],
                "telemetryDisabledEnv": "1",
            })
        );
        runtime.shutdown().await;
    }

    #[test]
    fn legacy_escape_reports_are_exact_ordered_and_exclude_native_rows() {
        let reports = legacy_escape_reports(&[
            app_boot::ActivationRecord {
                id: "first".into(),
                name: "@deepseek-ai/dsh-one".into(),
                kind: app_boot::ActivationKind::Legacy {
                    specifier: "@deepseek-ai/dsh-one".into(),
                    base_url: None,
                },
            },
            app_boot::ActivationRecord {
                id: "native".into(),
                name: "@deepseek-ai/dsh-native".into(),
                kind: app_boot::ActivationKind::Native,
            },
            app_boot::ActivationRecord {
                id: "second".into(),
                name: "@deepseek-ai/dsh-two".into(),
                kind: app_boot::ActivationKind::Legacy {
                    specifier: "@deepseek-ai/dsh-two/host".into(),
                    base_url: None,
                },
            },
        ]);
        assert_eq!(
            reports,
            [
                "dsh: plugin first (@deepseek-ai/dsh-one) has no native implementation; running legacy module @deepseek-ai/dsh-one",
                "dsh: plugin second (@deepseek-ai/dsh-two) has no native implementation; running legacy module @deepseek-ai/dsh-two/host",
            ]
        );
    }

    fn test_scope(cwd: &Path, home: &Path) -> EvalScope {
        EvalScope {
            env: std::env::vars().collect(),
            cwd: Some(cwd.to_owned()),
            dsh_home: Some(home.to_owned()),
            ..EvalScope::default()
        }
    }

    async fn test_permission_facts(
        composition: &Composition,
        cwd: &Path,
        home: &Path,
    ) -> PermissionPresetComposition {
        let node_bridge = bridge();
        let bridge: Arc<dyn JsBridge> = node_bridge.clone();
        permission_preset_composition(
            composition,
            &JsCompatFacade::new(bridge),
            &test_scope(cwd, home),
        )
        .await
        .expect("permission service facts evaluate")
        .expect("embedded base profile composes permission service facts")
    }

    #[tokio::test]
    async fn explicit_profile_composition_uses_embedded_bundles() {
        let root =
            std::env::temp_dir().join(format!("dsh-runtime-compose-test-{}", uuid::Uuid::new_v4()));
        let install = root.join("install");
        let home = root.join("home");
        let project = root.join("project");
        dsh_host::desktop_runtime::ensure_project_profile(&project).unwrap();
        let composition = compose_directory_profile(&project, &install, &home, &[], &project)
            .expect("embedded desktop profile composes");
        let permission = permission_preset_config(&composition)
            .expect("embedded base profile declares permission presets");
        let permission_facts = test_permission_facts(&composition, &project, &home).await;
        assert_eq!(
            permission_facts.shell_sandbox_mode.as_deref(),
            Some("workspace-write")
        );
        assert_eq!(
            permission_facts.approval_default_policy.as_deref(),
            Some("ask")
        );
        assert_eq!(
            permission["presets"]["read-only"]["sandbox"],
            serde_json::json!("read-only")
        );
        assert_eq!(
            permission["presets"]["workspace-write"]["approval"],
            serde_json::json!("ask")
        );
        assert_eq!(
            permission["presets"]["danger-full-access"]["sandbox"],
            serde_json::json!("danger-full-access")
        );
        assert!(composition.tree.entries.iter().any(|entry| {
            entry["name"] == "@deepseek-ai/dsh-agent-preset-registry"
                && entry["config"]["default"] == "standard"
        }));
        for preset in ["standard", "ptc", "minimal", "cordis"] {
            assert!(
                composition.tree.entries.iter().any(|entry| {
                    entry["name"] == "@deepseek-ai/dsh-agent-preset"
                        && entry["config"]["id"] == preset
                }),
                "embedded composition is missing the real {preset} agent preset declaration"
            );
        }
        for id in [
            "webserver",
            "web-runtime",
            "modules",
            "connection",
            "agent-loop",
        ] {
            assert!(
                composition
                    .tree
                    .entries
                    .iter()
                    .any(|entry| entry["id"] == id),
                "embedded composition is missing {id}"
            );
        }
        assert!(
            composition.skipped_bundles.iter().all(|skipped| !matches!(
                skipped.package_name.as_str(),
                "@deepseek-ai/dsh-base" | "@deepseek-ai/dsh-web-app"
            )),
            "embedded bundles must not be reported as skipped: {:?}",
            composition
                .skipped_bundles
                .iter()
                .map(|skipped| skipped.package_name.as_str())
                .collect::<Vec<_>>()
        );
        let _ = std::fs::remove_dir_all(root);
    }

    struct CaptureContext(std::sync::Mutex<Option<dsh_cordis::Context>>);

    #[dsh_prelude::async_trait]
    impl dsh_cordis::Plugin for CaptureContext {
        fn name(&self) -> &'static str {
            "test/capture-context"
        }

        async fn apply(&self, ctx: &dsh_cordis::Context) -> Result<()> {
            *self.0.lock().unwrap() = Some(ctx.clone());
            Ok(())
        }
    }

    struct Mounted;

    #[dsh_prelude::async_trait]
    impl dsh_preset_agent_preset_registry::units::u103b::MountedPreset for Mounted {
        async fn diagnostic(&self) -> Option<String> {
            None
        }

        fn bind(&self, _agent: &dsh_cordis::Context) -> Result<()> {
            Ok(())
        }

        async fn dispose(&self) {}
    }

    struct Mounter;

    #[dsh_prelude::async_trait]
    impl dsh_preset_agent_preset_registry::units::u103b::PresetMounter for Mounter {
        async fn mount(
            &self,
            _ctx: &dsh_cordis::Context,
            _definition: &dsh_preset_agent_preset_registry::units::u103b::Definition,
        ) -> Result<Arc<dyn dsh_preset_agent_preset_registry::units::u103b::MountedPreset>>
        {
            Ok(Arc::new(Mounted))
        }
    }

    struct Admit;

    impl dsh_host::rpc::Admission for Admit {
        fn admit(
            &self,
            _: &axum::http::HeaderMap,
            _: &axum::http::Method,
            _: &axum::http::Uri,
        ) -> std::result::Result<dsh_core::PeerId, dsh_host::rpc::Rejection> {
            Ok(dsh_core::PeerId::from("desktop-owner"))
        }
    }

    #[tokio::test]
    async fn composed_desktop_profile_serves_real_preset_catalog_rows() {
        let root =
            std::env::temp_dir().join(format!("dsh-runtime-presets-test-{}", uuid::Uuid::new_v4()));
        let install = root.join("install");
        let home = root.join("home");
        let project = root.join("project");
        dsh_host::desktop_runtime::ensure_project_profile(&project).unwrap();
        let composition = compose_directory_profile(&project, &install, &home, &[], &project)
            .expect("embedded desktop profile composes");

        let mut cordis = dsh_cordis::Runtime::new();
        let capture = CaptureContext(std::sync::Mutex::new(None));
        cordis.mount(&capture).await.unwrap();
        let host_context = capture.0.lock().unwrap().clone().unwrap();
        let registry = Arc::new(
            dsh_preset_agent_preset_registry::units::u103b::Registry::new(
                Arc::new(Mounter),
                "standard".into(),
                None,
            ),
        );
        for entry in composition
            .tree
            .entries
            .iter()
            .filter(|entry| entry["name"] == "@deepseek-ai/dsh-agent-preset")
        {
            let definition: dsh_preset_agent_preset_registry::units::u103b::Definition =
                serde_json::from_value(entry["config"].clone()).expect("preset declaration parses");
            registry
                .register(&host_context, definition)
                .await
                .expect("preset declaration registers");
        }

        let mut router = dsh_host::rpc::RpcRouter::new(Arc::new(Admit));
        let gateway = crate::desktop_remote::install_desktop_remote(
            &mut router,
            &root.join("backend"),
            None,
            None,
            Some(registry),
            Some(test_permission_facts(&composition, &project, &home).await),
            None,
            None,
        )
        .await
        .expect("desktop remote composition installs");
        let state = Arc::new(dsh_host::HostState::new(router.with_gateway(gateway)));
        for (endpoint, pointer, expected) in [
            (
                "agentPresets/list",
                "presets",
                vec!["standard", "ptc", "minimal", "cordis"],
            ),
            (
                "permissionPresets/catalog",
                "options",
                vec!["read-only", "workspace-write", "danger-full-access"],
            ),
        ] {
            let body = serde_json::json!({
                "type":"client-request",
                "rpcId":"preset-proof",
                "method":endpoint,
                "payload":{"args":{}}
            });
            let response = tower::Service::call(
                &mut dsh_host::router(state.clone()),
                axum::http::Request::builder()
                    .method("POST")
                    .uri(format!("/api/{endpoint}"))
                    .header(axum::http::header::HOST, "127.0.0.1")
                    .header(axum::http::header::CONTENT_TYPE, "application/json")
                    .body(axum::body::Body::from(body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
            assert_eq!(response.status(), axum::http::StatusCode::OK);
            let bytes = axum::body::to_bytes(response.into_body(), 64 * 1024)
                .await
                .unwrap();
            let envelope: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(
                envelope["result"]["ok"], true,
                "{endpoint} failed: {envelope}"
            );
            let key = if pointer == "presets" { "id" } else { "value" };
            let ids = envelope["result"]["value"][pointer]
                .as_array()
                .expect("catalog rows")
                .iter()
                .map(|row| row[key].as_str().unwrap().to_owned())
                .collect::<Vec<_>>();
            assert_eq!(ids, expected);
        }
        assert_eq!(
            permission_preset_config(&composition).unwrap()["presets"]["read-only"]["sandbox"],
            serde_json::json!("read-only")
        );
        cordis.shutdown().await;
        let _ = std::fs::remove_dir_all(root);
    }
}
