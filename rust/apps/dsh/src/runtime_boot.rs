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
    self as app_boot, Booted, ComposeProfile, Composition, LaunchEnvironment, Platform, Registry,
    agent_plane_bridge::{install_agent_plane_bridge, install_tool_result_bridge},
    boot_with, compose_profile, embedded_bundle_patches, environment, load_overlay_patches,
    required_startup_entry_ids,
    subagent_service::NativeSubagentService,
};
use dsh_boot_cmdline::units::u100a::{AppExit, AppReady, Launcher};
use dsh_boot_plugin_manager::units::u094b::manager::{
    PluginManagerNativeFactory, PluginManagerProfileContext, PluginManagerProfileContextProvider,
};
use dsh_boot_plugin_manager::units::u094c::tools::PluginManagerToolNativeFactory;
#[cfg(test)]
use dsh_cordis::js_bridge::NodeJsBridgeConfig;
use dsh_cordis::js_bridge::{EvalScope, JsBridge, JsCompatFacade, JsHostServiceHandler, NodeJsBridge};
use dsh_core_agent::LiveAgentRegistry;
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
    /// Receives the composition fingerprint as soon as the profile is
    /// composed, before activation (`None` inside when the executable's
    /// identity is unknown).
    pub composed: Option<Arc<watch::Sender<Option<Option<String>>>>>,
    /// Variables an embedding shell supplies to the Host plane without
    /// mutating process-global environment shared with its UI runtime.
    pub environment_overrides: Vec<(String, String)>,
    /// Receives the composition-derived agent preset roster before activation,
    /// for the desktop Host's early `agentPresets/list` endpoint.
    pub agent_presets: Option<Arc<watch::Sender<Option<serde_json::Value>>>>,
    /// When present, activation work waits until this gate sends `true`. The
    /// composition fingerprint is still published first so early disk-backed
    /// desktop endpoints can serve shell content while the full profile sleeps.
    pub activation: Option<watch::Receiver<bool>>,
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
    pub provider_settings: Option<dsh_api_settings_controller::units::u006b::SettingsFormsAdapter>,
    /// Digest of the executable and every composition input; `None` when the
    /// executable's identity is unknown.
    pub composition_fingerprint: Option<String>,
    /// Late-bound facade backing worker `sessionController` projection calls.
    /// The desktop Host installs its BrowserBackend adapter here after boot.
    pub session_controller:
        Arc<app_boot::session_controller_bridge::SessionControllerBridgeService>,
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
    let mut composed_layers = Vec::new();
    let mut push =
        |label: String, path: Option<PathBuf>, values: Vec<dsh_prelude::serde_json::Value>| {
            labels.extend(std::iter::repeat_n(label.clone(), values.len()));
            patches.extend(values.iter().cloned());
            composed_layers.push(app_boot::ProfileLayer {
                label,
                paths: path.into_iter().collect(),
                patches: values,
            });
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
                push(bundle.clone(), None, include::parse_patch(content, &path)?);
            }
        } else if let Some(values) = layers.remove(&bundle) {
            push(bundle, None, values);
        }
        // Missing, platform-refused, and compatibility-refused bundles are
        // already facts in `profile.skipped_bundles`. As in the oracle, loading
        // stays silent here; the launcher reports those facts once at startup.
    }
    push(
        profile.patch_path.display().to_string(),
        Some(profile.patch_path.clone()),
        profile.patches.clone(),
    );
    let home_patch = home.join(app_boot::PROFILE_PATCH_FILENAME);
    if home_patch.try_exists()? {
        push(
            home_patch.display().to_string(),
            Some(home_patch.clone()),
            load_overlay_patches("dsh", &home_patch).map_err(|message| anyhow!(message))?,
        );
    }
    for overlay in overlays {
        let path = cwd.join(overlay);
        push(
            path.display().to_string(),
            Some(path.clone()),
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
        layers: composed_layers,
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

/// Publishes the profile's live reload for the plugin manager (oracle
/// `Hmr.reconcileProfile`): the profile is composed again exactly as at boot
/// and the booted loader mounts the rows the composition adds and disposes
/// those it drops or disables, so install, enable, disable and remove take
/// effect without a restart.
struct DesktopLiveProfile {
    options: RuntimeBootOptions,
}

#[dsh_prelude::async_trait]
impl dsh_cordis::Plugin for DesktopLiveProfile {
    fn name(&self) -> &'static str {
        "desktop-live-profile"
    }

    async fn apply(&self, ctx: &dsh_cordis::Context) -> Result<()> {
        let facade: Arc<dyn dsh_boot_plugin_manager::units::u094b::manager::PluginHmrFacade> =
            Arc::new(DesktopLiveProfileReload {
                options: self.options.clone(),
                services: ctx.weak_services(),
                exclusive: tokio::sync::Mutex::new(()),
            });
        ctx.provide(
            dsh_boot_plugin_manager::units::u094b::manager::PLUGIN_HMR_SERVICE_KEY,
            Arc::new(facade),
        )?;
        Ok(())
    }
}

struct DesktopLiveProfileReload {
    options: RuntimeBootOptions,
    services: dsh_cordis::WeakServices,
    /// One recomposition at a time, as the oracle's `runExclusive`.
    exclusive: tokio::sync::Mutex<()>,
}

#[dsh_prelude::async_trait]
impl dsh_boot_plugin_manager::units::u094b::manager::PluginHmrFacade for DesktopLiveProfileReload {
    async fn reconcile_profile(
        &self,
        required: &[String],
    ) -> std::result::Result<
        (
            Vec<String>,
            Option<dsh_boot_plugin_manager::units::u094c::types::RestartReason>,
        ),
        String,
    > {
        let _exclusive = self.exclusive.lock().await;
        let live = self
            .services
            .get::<dsh_vendor_loader::units::u101b::LiveLoader>(
                dsh_vendor_loader::units::u101b::LIVE_LOADER_SERVICE_KEY,
            )
            .ok_or_else(|| "the desktop profile loader is not running".to_owned())?;
        let entries = compose(&self.options)
            .map_err(|error| format!("{error:#}"))?
            .tree
            .entries;
        let change = live
            .reconcile(entries)
            .await
            .map_err(|error| format!("{error:#}"))?;
        tracing::info!(added = ?change.added, removed = ?change.removed, "desktop profile reloaded live");
        if change
            .warnings
            .iter()
            .any(|warning| required.contains(&warning.id))
        {
            return Err(dsh_vendor_loader::units::u101b::activation_diagnostic(
                "dsh",
                &change.warnings,
            ));
        }
        Ok((
            change
                .warnings
                .iter()
                .map(dsh_vendor_loader::units::u101b::inactive_diagnostic_line)
                .collect(),
            None,
        ))
    }
}

/// `@deepseek-ai/dsh-hmr` on the desktop: the native profile watcher
/// (`dsh_boot_hmr`) over the same live reconcile the plugin manager uses, so
/// editing the profile manifest or patches reloads the profile without a
/// restart. Module roots stay opt-in (`root: []` in dsh-base), so module
/// replacement is not offered.
struct DesktopHmrFactory {
    options: RuntimeBootOptions,
    profile_dir: PathBuf,
}

impl dsh_vendor_loader::units::u101b::NativeFactory for DesktopHmrFactory {
    fn required_services(&self) -> &[String] {
        &[]
    }

    fn create(&self, _config: serde_json::Value) -> Result<Arc<dyn dsh_cordis::Plugin>> {
        Ok(Arc::new(DesktopHmrPlugin {
            options: self.options.clone(),
            profile_dir: self.profile_dir.clone(),
        }))
    }
}

struct DesktopHmrPlugin {
    options: RuntimeBootOptions,
    profile_dir: PathBuf,
}

#[dsh_prelude::async_trait]
impl dsh_cordis::Plugin for DesktopHmrPlugin {
    fn name(&self) -> &'static str {
        "hmr"
    }

    async fn apply(&self, ctx: &dsh_cordis::Context) -> Result<()> {
        use dsh_boot_hmr::units::u100a::{HmrPlugin, ProfileFiles, WatchConfig};
        let reload = DesktopLiveProfileReload {
            options: self.options.clone(),
            services: ctx.weak_services(),
            exclusive: tokio::sync::Mutex::new(()),
        };
        let dir = &self.profile_dir;
        let patches = ["cordis.yml", "cordis.patch.yml"]
            .iter()
            .map(|name| dir.join(name))
            .collect();
        HmrPlugin {
            runtime: Arc::new(DesktopHmrRuntime(reload)),
            config: WatchConfig {
                base: dir.clone(),
                roots: Vec::new(),
                ignored: Vec::new(),
                debounce: std::time::Duration::from_millis(300),
                interval: std::time::Duration::from_secs(1),
                profile: Some(ProfileFiles {
                    manifest: dir.join("package.json"),
                    patches,
                    started_bundles: Vec::new(),
                }),
            },
        }
        .apply(ctx)
        .await
    }
}

struct DesktopHmrRuntime(DesktopLiveProfileReload);

#[dsh_prelude::async_trait]
impl dsh_boot_hmr::units::u100a::Runtime for DesktopHmrRuntime {
    async fn loaded_modules(&self) -> Result<Option<dsh_boot_hmr::units::u100a::ModuleGraph>> {
        // No module roots are watched (`root: []`), so there is nothing to
        // compare; `None` would make every profile edit demand a restart.
        Ok(Some(dsh_boot_hmr::units::u100a::ModuleGraph::default()))
    }

    async fn invalidate_manifest(&self, _: &Path) -> Result<()> {
        Ok(())
    }

    async fn reconcile(
        &self,
        required: &[String],
        _: &dsh_boot_hmr::units::u100a::Replacement,
    ) -> Result<dsh_boot_hmr::units::u100a::Reconciliation> {
        use dsh_boot_plugin_manager::units::u094b::manager::PluginHmrFacade as _;
        let (warnings, _) = self.0.reconcile_profile(required).await.map_err(|error| anyhow!(error))?;
        Ok(dsh_boot_hmr::units::u100a::Reconciliation {
            warnings,
            ..Default::default()
        })
    }

    async fn refresh_path(&self, _: &Path) -> Result<()> {
        Ok(())
    }

    async fn reload_modules(&self, _: &dsh_boot_hmr::units::u100a::Replacement) -> Result<()> {
        Ok(())
    }

    async fn request_restart(&self) -> Result<()> {
        Ok(())
    }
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
    Ok(composition)
}

/// The oracle's `reportSkippedBundles` line for one composition fact. Bundle
/// loading and live recomposition only record skipped bundles; the launcher
/// owns this stderr report and emits it once per startup. The oracle's
/// row-level compatibility denial is a separate activation-preflight diagnostic.
fn skipped_bundle_lines(composition: &Composition) -> Vec<String> {
    composition
        .skipped_bundles
        .iter()
        .map(|skipped| {
            format!(
                "dsh: skipping profile bundle {}: {}",
                serde_json::to_string(&skipped.package_name).unwrap_or_default(),
                skipped.reason
            )
        })
        .collect()
}

fn report_skipped_bundles(composition: &Composition) {
    for line in skipped_bundle_lines(composition) {
        eprintln!("{line}");
    }
}

fn active_row<'a>(composition: &'a Composition, name: &str) -> Option<&'a serde_json::Value> {
    composition.tree.entries.iter().rev().find(|row| {
        row.get("name").and_then(serde_json::Value::as_str) == Some(name)
            && row.get("disabled") != Some(&serde_json::Value::Bool(true))
    })
}

fn static_preset_plugins_valid(value: &serde_json::Value) -> bool {
    let Some(rows) = value.as_array() else {
        return false;
    };
    rows.iter().all(|row| {
        row.is_object()
            && row
                .get("name")
                .and_then(serde_json::Value::as_str)
                .is_some_and(|name| !name.is_empty())
            && (row.get("group") != Some(&serde_json::Value::Bool(true))
                || row.get("config").is_some_and(static_preset_plugins_valid))
    })
}

/// Composition-derived `agentPresets/list` answer used before activation. It
/// carries declaration metadata without mounting the preset plugin graph; a
/// malformed declaration is still marked broken so the seat does not offer it
/// as usable. Activation may later refine that health with mount diagnostics.
fn static_agent_preset_roster(composition: &Composition) -> serde_json::Value {
    let registry_config = active_row(composition, "@deepseek-ai/dsh-agent-preset-registry")
        .and_then(|row| row.get("config"))
        .and_then(serde_json::Value::as_object);
    let default_id = registry_config
        .and_then(|config| {
            config
                .get("selectedDefault")
                .or_else(|| config.get("default"))
        })
        .and_then(serde_json::Value::as_str)
        .filter(|id| !id.is_empty());
    let mut rows: Vec<(f64, String, serde_json::Map<String, serde_json::Value>)> = Vec::new();
    for entry in &composition.tree.entries {
        if entry.get("name").and_then(serde_json::Value::as_str)
            != Some("@deepseek-ai/dsh-agent-preset")
            || entry.get("disabled") == Some(&serde_json::Value::Bool(true))
        {
            continue;
        }
        let Some(config) = entry.get("config").and_then(serde_json::Value::as_object) else {
            continue;
        };
        let Some(id) = config
            .get("id")
            .and_then(serde_json::Value::as_str)
            .filter(|id| !id.is_empty())
        else {
            continue;
        };
        let mut row = serde_json::Map::new();
        row.insert("id".into(), serde_json::json!(id));
        for key in ["name", "description"] {
            if let Some(value) = config.get(key).and_then(serde_json::Value::as_str) {
                row.insert(key.into(), serde_json::json!(value));
            }
        }
        if !config
            .get("plugins")
            .is_some_and(static_preset_plugins_valid)
        {
            row.insert(
                "broken".into(),
                serde_json::json!("preset plugins must be a list of plugin rows"),
            );
        }
        row.insert(
            "isDefault".into(),
            serde_json::json!(Some(id) == default_id),
        );
        let order = config
            .get("order")
            .and_then(serde_json::Value::as_f64)
            .unwrap_or(f64::INFINITY);
        if let Some(index) = rows
            .iter()
            .position(|(_, existing_id, _)| existing_id == id)
        {
            rows[index] = (order, id.to_owned(), row);
        } else {
            rows.push((order, id.to_owned(), row));
        }
    }
    rows.sort_by(|(left_order, left_id, _), (right_order, right_id, _)| {
        left_order
            .total_cmp(right_order)
            .then_with(|| left_id.cmp(right_id))
    });
    serde_json::json!({
        "presets": rows.into_iter().map(|(_, _, row)| serde_json::Value::Object(row)).collect::<Vec<_>>()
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

/// Variables only the native client reads (launch tracing and its replay
/// and tree diagnostics), which differ per launch and never reach the
/// composition, so they stay out of the composition fingerprint.
fn client_only_variable(name: &str) -> bool {
    name == "DSH_LAUNCH_TRACE" || name.starts_with("DSH_NATIVE_")
}

fn launch_environment(options: &RuntimeBootOptions) -> Result<(LaunchEnvironment, Vec<String>)> {
    let mut warnings = Vec::new();
    let inherited = std::env::vars().chain(options.environment_overrides.iter().cloned());
    let environment = environment(&options.cwd, &options.home, inherited, |warning| {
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


/// Marks bridge activations failed in the loader projection when their worker
/// dies. The projection is the mirror the client renders, so a crashed plugin
/// reads as an honest failure instead of a silently live entry whose callbacks
/// no longer exist; the transport already fails their invocations fast, and
/// the next demand spawns a fresh worker.
struct WorkerCrashMarker {
    loader: Arc<dsh_vendor_loader::units::u101b::activation::LoaderService>,
    entries: Vec<String>,
}

#[dsh_prelude::async_trait]
impl JsHostServiceHandler for WorkerCrashMarker {
    async fn call(&self, _service: &str, _params: serde_json::Value) -> Result<Option<serde_json::Value>, String> {
        Ok(None)
    }

    fn worker_exited(&self) {
        for id in &self.entries {
            self.loader.mark_failure(
                id,
                "plugin worker crashed; the activation's registrations are gone. Reload the profile to reactivate it.",
            );
        }
        if !self.entries.is_empty() {
            tracing::warn!(
                entries = self.entries.len(),
                "plugin worker exited: bridge activations marked failed in the loader projection"
            );
        }
    }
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
    report_skipped_bundles(&composition);
    let live_profile = DesktopLiveProfile {
        options: options.clone(),
    };
    tracing::info!(
        profile = %options.profile_name,
        entries = composition.tree.entries.len(),
        "profile boot: composition settled"
    );
    let (environment, mut warnings) = launch_environment(&options)?;
    let composition_fingerprint = dsh_app_web::composition_fingerprint(&serde_json::json!({
        "profile": options.profile_name,
        "directory": composition.directory,
        "entries": composition.tree.entries,
        "layers": composition.layers.iter().map(|layer| &layer.patches).collect::<Vec<_>>(),
        "environment": environment
            .values()
            .into_iter()
            .filter(|(name, _)| !client_only_variable(name))
            .collect::<std::collections::BTreeMap<_, _>>(),
        "cwd": options.cwd,
        "home": options.home,
        "install": options.install_directory,
        "overlays": options.overlays,
        "args": options.args,
        "platform": [std::env::consts::OS, std::env::consts::ARCH],
    }));
    if let Some(composed) = &options.composed {
        composed.send_replace(Some(composition_fingerprint.clone()));
    }
    if let Some(agent_presets) = &options.agent_presets {
        agent_presets.send_replace(Some(static_agent_preset_roster(&composition)));
    }
    if let Some(mut activation) = options.activation.clone() {
        tracing::info!(
            profile = %options.profile_name,
            "profile boot: activation waiting for demand"
        );
        activation
            .wait_for(|open| *open)
            .await
            .map_err(|_| anyhow!("profile activation demand channel closed"))?;
        tracing::info!(
            profile = %options.profile_name,
            "profile boot: activation demanded"
        );
    }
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
    let browser_surface_stubs = if options.profile_name == "desktop" {
        dsh_app_cli::browser_surface_factories::register_browser_surface_factories(
            &composition,
            &mut registry,
        )
    } else {
        0
    };
    tracing::info!(
        browser_surface_stubs,
        "profile boot: browser compatibility entries bound natively"
    );
    // The desktop Host composes PermissionPresetService from this row's config
    // (`permission_preset_composition`); its legacy module would duplicate the
    // service and reject the native shell, which carries no `sandboxMode`.
    if options.profile_name == "desktop" && permission_preset_config(&composition).is_some() {
        dsh_app_cli::browser_surface_factories::register_host_served_factory(
            &mut registry,
            "@deepseek-ai/dsh-permission-presets",
        );
    }
    registry.register_default(
        "@deepseek-ai/dsh-plugin-manager",
        Arc::new(PluginManagerNativeFactory::default()),
    );
    if options.profile_name == "desktop" {
        registry.register_default(
            "@deepseek-ai/dsh-hmr",
            Arc::new(DesktopHmrFactory {
                options: options.clone(),
                profile_dir: composition.directory.clone(),
            }),
        );
    }
    registry.register_default(
        "@deepseek-ai/dsh-plugin-manager/tools",
        Arc::new(PluginManagerToolNativeFactory::default()),
    );
    let inventory = app_boot::inventory_composition(&composition, &registry);
    let ProfileResolution {
        profile: resolution_profile,
        resolution,
        bridge: node_bridge,
        lazy_snapshot,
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
    let provider_settings_profile = options.profile_directory.as_ref().map(|_| {
        crate::settings_profile::ProviderProfileSource {
            document: resolution_profile.patch_path.clone(),
            bundle_patches: composition
                .layers
                .iter()
                .filter(|layer| layer.paths.is_empty())
                .flat_map(|layer| layer.patches.iter().cloned())
                .collect(),
            name: options.profile_name.clone(),
            home: options.home.clone(),
            overlays: options
                .overlays
                .iter()
                .map(|path| options.cwd.join(path))
                .collect(),
        }
    });
    let session_controller =
        Arc::new(app_boot::session_controller_bridge::SessionControllerBridgeService::default());
    let session_controller_bridge =
        app_boot::session_controller_bridge::SessionControllerBridgeProvider::new(
            node_bridge.clone(),
            session_controller.clone(),
        );
    let session_persistence_bridge =
        app_boot::session_persistence_bridge::SessionPersistenceBridgeProvider {
            bridge: node_bridge.clone(),
            profile_dir: Some(composition.directory.clone()),
        };
    let node_bridge_diet = Arc::new(
        dsh_app_cli::js_bridge_diet::NodeJsBridgeDiet::new(node_bridge.clone())
            .with_lazy_decision_snapshot(lazy_snapshot),
    );
    node_bridge_diet.start_lazy_reaper();
    let bridge: Arc<dyn JsBridge> = node_bridge_diet.clone();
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
        &[
            &session_controller_bridge,
            &session_persistence_bridge,
            &plugin_packages,
            &launcher,
            &profile_context_provider,
            &live_profile,
        ],
    )
    .await;
    let mut booted = match booted {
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
        if let Some(tools) = booted
            .runtime
            .get::<dsh_core_tools::units::u022a::ToolRegistry>("tools")
        {
            install_tool_result_bridge(&node_bridge, &tools);
        }
        install_agent_plane_bridge(
            &node_bridge,
            (*agents).clone(),
            subagents,
            Some(credentials),
            booted.runtime.get("deepseekAuth"),
            booted.runtime.get("sandboxPolicy"),
            booted.runtime.get("approval"),
        );
    }
    if let Some(loader) = booted
        .runtime
        .get::<dsh_vendor_loader::units::u101b::activation::LoaderService>("loader")
    {
        let entries: Vec<String> = booted
            .activations
            .iter()
            .filter(|activation| matches!(activation.kind, app_boot::ActivationKind::Legacy { .. }))
            .map(|activation| activation.id.clone())
            .collect();
        node_bridge.add_host_service_handler(Arc::new(WorkerCrashMarker {
            loader,
            entries,
        }));
    }
    warnings.extend(
        booted
            .warnings
            .iter()
            .map(|warning| format!("{}: {}", warning.id, warning.message)),
    );
    let provider_settings = match provider_settings_profile {
        Some(source) => match source.forms(&mut booted.runtime, &facade, &scope, &booted.activations).await {
            Ok(forms) => Some(forms),
            Err(error) => {
                booted.runtime.shutdown().await;
                return Err(error);
            }
        },
        None => None,
    };
    let boot_diff = app_boot::boot_diff(&inventory, &booted.activations);
    Ok(RuntimeBoot {
        booted,
        warnings,
        inventory,
        boot_diff,
        permission_presets,
        provider_settings,
        composition_fingerprint,
        session_controller,
        ready,
        exit_requests,
    })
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
        dsh_app_cli::profile_resolution::overlay_materialized_payload(
            &mut resolution,
            &root,
            &[(name.into(), package, None)],
        );
        let loader =
            dsh_app_cli::profile_resolution::write_resolution_loader(&root, &resolution).unwrap();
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

    #[test]
    fn skipped_bundle_report_lines_cover_a_version_gate_once() {
        let root =
            std::env::temp_dir().join(format!("dsh-runtime-skipped-test-{}", uuid::Uuid::new_v4()));
        let install = root.join("install");
        let home = root.join("home");
        let project = root.join("project");
        let gated = project.join("node_modules/gated");
        std::fs::create_dir_all(&gated).unwrap();
        std::fs::write(
            project.join("package.json"),
            r#"{"name":"dsh-profile-test","private":true,"dsh":{"profile":{"bundles":["gated"]}}}
"#,
        )
        .unwrap();
        std::fs::write(project.join("cordis.patch.yml"), "[]\n").unwrap();
        std::fs::write(
            gated.join("package.json"),
            r#"{"name":"gated","version":"1.0.0","engines":{"dsh":"<0.0.1"},"dsh":{"bundle":{"patch":"cordis.patch.yml"}}}
"#,
        )
        .unwrap();
        std::fs::write(gated.join("cordis.patch.yml"), "[]\n").unwrap();

        let composition = compose_directory_profile(&project, &install, &home, &[], &project)
            .expect("a version-gated bundle still composes the remaining profile");
        assert_eq!(composition.skipped_bundles.len(), 1);
        let skipped = &composition.skipped_bundles[0];
        assert_eq!(skipped.package_name, "gated");
        assert!(
            skipped
                .reason
                .contains("Plugin gated@1.0.0 is incompatible with dsh"),
            "the loader's version-gate reason is retained: {}",
            skipped.reason
        );
        assert_eq!(
            skipped_bundle_lines(&composition),
            vec![format!(
                "dsh: skipping profile bundle \"gated\": {}",
                skipped.reason
            )],
            "the launcher report has exactly one line for the one skipped bundle"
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
        let early_roster = static_agent_preset_roster(&composition);
        let early_ids = early_roster["presets"]
            .as_array()
            .expect("early preset rows")
            .iter()
            .map(|row| row["id"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>();
        assert_eq!(early_ids, vec!["standard", "ptc", "minimal", "cordis"]);
        assert_eq!(
            early_roster["presets"][0]["isDefault"],
            serde_json::json!(true)
        );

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
