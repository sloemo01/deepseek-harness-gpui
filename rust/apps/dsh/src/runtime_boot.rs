//! Composition-root glue between the native Host process and the migrated
//! Cordis profile boot stack.
//!
//! Oracle: `apps/cli/src/profile-boot.ts` and `apps/desktop-host/src/index.ts`.
//! This module deliberately owns no plugin behavior. It resolves launch facts,
//! composes the profile patch layers in oracle order, supplies launcher-owned
//! services, activates the tree through the canonical loader, and keeps the
//! booted runtime alive for exactly the Host lifetime.

pub use dsh_app_cli::profile_resolution::install_anchor;
use crate::crashing_plugins::Crash;
use dsh_app_cli::profile_resolution::{ProfileResolution, prepare_profile_resolution};
use dsh_boot_app_boot::units::u093a::{
    self as app_boot, Booted, ComposeProfile, Composition, LaunchEnvironment, Platform, Registry,
    agent_plane_bridge::{install_agent_plane_bridge, install_tool_result_bridge},
    boot_with, compose_profile, embedded_bundle_patches, environment, keep_reports_off, load_overlay_patches,
    required_startup_entry_ids,
    subagent_service::NativeSubagentService,
};
use dsh_boot_cmdline::units::u100a::{AppExit, AppReady, AppReadyHandler, Launcher};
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
    time::Duration,
};
use tokio::sync::watch;

/// Root config content written before activation. The composed tree is patch
/// layers over this intentionally empty root, as in `profile-boot.ts`.
const PROFILE_ROOT_CONFIG: &str = "# dsh profile root — an empty entry list. The tree is composed as patches:\n# each bundle in package.json's dsh.profile.bundles, then cordis.patch.yml, then any\n# --patch overlays. Edit cordis.patch.yml, not this file.\n[]\n";

/// Handlers of the embedding Host for calls of the plugin worker.
#[derive(Clone, Default)]
pub struct HostServices(pub Vec<Arc<dyn JsHostServiceHandler>>);

impl std::fmt::Debug for HostServices {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "HostServices({})", self.0.len())
    }
}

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
    /// When present, wait briefly for the desktop to request activation. The
    /// composition fingerprint is still published first so early disk-backed
    /// desktop endpoints can serve shell content before the full profile starts.
    pub activation: Option<watch::Receiver<bool>>,
    /// The settings document at launch, whose saved plugin settings the
    /// profile rows take over. Live recompositions use the same values: a later
    /// change reaches its plugin directly, and a row whose config differs from
    /// the mounted one would restart, with any running subagents in it.
    pub saved_settings: Option<Arc<serde_json::Value>>,
    /// What the last composition sets in the rows a person can edit.
    pub profile_rows: Arc<dsh_app_web::backend::ProfileRows>,
    /// Plugins left out for the rest of this run; shared by every recomposition.
    pub crashing: Arc<crate::crashing_plugins::CrashingPlugins>,
    /// What the embedding Host answers for plugins that call it while they start.
    pub host_services: HostServices,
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
    /// Late-bound Host dispatcher behind plugin services such as
    /// `workspaceController`; the desktop Host installs it after boot.
    pub remote_services: Arc<app_boot::remote_service_bridge::RemoteServiceBridge>,
    ready: Arc<AppReady>,
    exit_requests: watch::Receiver<Option<u8>>,
    _checked_links: app_boot::startup_links::CheckedLinks,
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

    /// Stop the running turns, as the original's agent loop does when it is
    /// disposed: each stores the answer it has so far. The services a turn
    /// needs for that are still mounted then.
    pub async fn stop_turns(&self) {
        let Some(agents) = self.booted.runtime.get::<LiveAgentRegistry>("agents") else {
            return;
        };
        if !agents.stop_turns(TURN_STOP_TIMEOUT).await {
            tracing::warn!("a turn was still running when DSH ended");
        }
    }

    pub async fn shutdown(self) {
        self.stop_turns().await;
        self.booted.runtime.shutdown().await;
    }
}

/// The longest a quit waits for the turns it stops.
const TURN_STOP_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(2);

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

/// Environment switch that binds the opt-in port batches.
///
/// Unlike the other `DSH_NATIVE_*` names this one decides which native
/// factories exist, so it belongs to the composition environment and to its
/// fingerprint: two launches that disagree must not share a cache.
const NATIVE_PORTS_ENV: &str = "DSH_NATIVE_PORTS";

/// Environment switch for stopping the plugin worker while the app is idle.
const WORKER_IDLE_STOP_ENV: &str = "DSH_WORKER_IDLE_STOP";
/// Overrides the configured inactive wait.
const WORKER_IDLE_SECS_ENV: &str = "DSH_WORKER_IDLE_SECS";
const DEFAULT_WORKER_IDLE_SECS: u64 = 300;

/// Directory holding the settings document, as the web backend resolves it
/// (`DSH_WEB_STATE_DIR`, else `$DSH_HOME/web-backend`).
fn settings_state_root(home: &Path) -> PathBuf {
    std::env::var_os("DSH_WEB_STATE_DIR")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join("web-backend"))
}

/// Idle stop policy from its three sources. A present environment flag wins
/// over the settings document, which is off unless it opts in; the wait
/// comes from `DSH_WORKER_IDLE_SECS`, then `inactiveSecs`, then five minutes.
fn idle_stop_policy(
    env_flag: Option<bool>,
    settings: Option<&serde_json::Value>,
    env_secs: Option<u64>,
) -> Option<dsh_app_cli::js_bridge_diet::WorkerIdleStop> {
    // On by default: an idle plugin worker is only resident cost, and the next
    // keystroke prewarms it before the message is sent. Either source can turn
    // it off, so a regression stays one setting away from a workaround.
    let enabled = env_flag.unwrap_or_else(|| {
        settings
            .and_then(|value| value.get("idleStop")?.as_bool())
            .unwrap_or(true)
    });
    if !enabled {
        return None;
    }
    let secs = env_secs
        .or_else(|| settings.and_then(|value| value.get("inactiveSecs")?.as_u64()))
        .unwrap_or(DEFAULT_WORKER_IDLE_SECS);
    Some(dsh_app_cli::js_bridge_diet::WorkerIdleStop {
        inactive_after: std::time::Duration::from_secs(secs),
    })
}

/// Read the environment switch and the `plugin-worker` section of the
/// settings document.
fn worker_idle_stop_policy(home: &Path) -> Option<dsh_app_cli::js_bridge_diet::WorkerIdleStop> {
    let settings = std::fs::read(settings_state_root(home).join("settings.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .and_then(|document| document.get("plugin-worker")?.get("value").cloned());
    let env_flag = std::env::var(WORKER_IDLE_STOP_ENV).ok().map(|value| {
        matches!(value.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on")
    });
    let env_secs = std::env::var(WORKER_IDLE_SECS_ENV)
        .ok()
        .and_then(|value| value.trim().parse::<u64>().ok());
    let policy = idle_stop_policy(env_flag, settings.as_ref(), env_secs);
    if let Some(policy) = &policy {
        tracing::info!(
            inactive_secs = policy.inactive_after.as_secs(),
            "plugin worker idle stop enabled"
        );
        watch_memory_pressure();
    }
    policy
}

/// Report macOS memory-pressure warnings to the idle stop, once per process.
#[cfg(target_os = "macos")]
fn watch_memory_pressure() {
    use std::ffi::c_void;
    const DISPATCH_MEMORYPRESSURE_WARN: usize = 0x2;
    const DISPATCH_MEMORYPRESSURE_CRITICAL: usize = 0x4;
    unsafe extern "C" {
        static _dispatch_source_type_memorypressure: c_void;
        fn dispatch_get_global_queue(identifier: isize, flags: usize) -> *mut c_void;
        fn dispatch_source_create(
            kind: *const c_void,
            handle: usize,
            mask: usize,
            queue: *mut c_void,
        ) -> *mut c_void;
        fn dispatch_source_set_event_handler_f(source: *mut c_void, handler: extern "C" fn(*mut c_void));
        fn dispatch_resume(object: *mut c_void);
    }
    extern "C" fn on_pressure(_: *mut c_void) {
        dsh_cordis::js_bridge::worker_idle_signals::memory_pressure();
    }
    static INSTALLED: std::sync::Once = std::sync::Once::new();
    INSTALLED.call_once(|| {
        // SAFETY: libdispatch calls with a valid source type and global queue;
        // the source lives for the process and is never released.
        unsafe {
            let source = dispatch_source_create(
                &raw const _dispatch_source_type_memorypressure,
                0,
                DISPATCH_MEMORYPRESSURE_WARN | DISPATCH_MEMORYPRESSURE_CRITICAL,
                dispatch_get_global_queue(0, 0),
            );
            if source.is_null() {
                tracing::warn!("memory pressure source unavailable");
                return;
            }
            dispatch_source_set_event_handler_f(source, on_pressure);
            dispatch_resume(source);
        }
    });
}

#[cfg(not(target_os = "macos"))]
fn watch_memory_pressure() {}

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
    let mut tree = include::compose(Vec::new(), patches, |index, message| {
        if let Some(label) = labels.get(index) {
            warnings.push(format!("{label}: {message}"));
        } else {
            warnings.push(message);
        }
    })?;
    keep_reports_off(&mut tree.entries, std::env::var("DSH_TELEMETRY_DISABLED").ok().as_deref());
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
        ctx.provide(dsh_app_web::backend::PROFILE_ROWS, self.options.profile_rows.clone())?;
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

/// Start the plugins that wait for a service the backend offers, which is
/// connected only after the profile has started.
pub async fn start_waiting_plugins(services: &dsh_cordis::WeakServices) {
    use dsh_boot_plugin_manager::units::u094b::manager::{PLUGIN_HMR_SERVICE_KEY, PluginHmrFacade};
    let waiting = services
        .get::<dsh_vendor_loader::units::u101b::activation::LoaderService>("loader")
        .is_some_and(|loader| {
            let entries = loader.entries();
            let mut missing = entries.iter().filter_map(|entry| entry.pending.as_ref()).flat_map(|pending| &pending.missing);
            missing.any(|service| services.has(service))
        });
    if !waiting {
        return;
    }
    let Some(profile) = services.get::<Arc<dyn PluginHmrFacade>>(PLUGIN_HMR_SERVICE_KEY) else { return };
    match profile.reconcile_profile(&[]).await {
        Ok((warnings, _)) => warnings.iter().for_each(|warning| tracing::warn!("{warning}")),
        Err(error) => tracing::warn!(%error, "the waiting plugins were not started"),
    }
}

/// Ids of the rows that run in the plugin worker.
fn worker_rows(live: &dsh_vendor_loader::units::u101b::LiveLoader) -> Vec<String> {
    let rows = live.rows().activations().into_iter();
    rows.filter(|row| matches!(row.kind, app_boot::ActivationKind::Legacy { .. })).map(|row| row.id).collect()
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
            );
        let entries = compose(&self.options)
            .map_err(|error| format!("{error:#}"))?
            .tree
            .entries;
        let Some(live) = live else {
            // A plugin that already runs may change its settings while others
            // still start.
            let starting = self
                .services
                .get::<dsh_vendor_loader::units::u101b::StartingLoader>(
                    dsh_vendor_loader::units::u101b::STARTING_LOADER_SERVICE_KEY,
                );
            return match starting {
                Some(starting) if starting.commit(entries, required).await.map_err(|error| format!("{error:#}"))? => {
                    Ok((Vec::new(), None))
                }
                _ => Err("the desktop profile loader is not running".to_owned()),
            };
        };
        let change = live
            .reconcile(entries)
            .await
            .map_err(|error| format!("{error:#}"))?;
        if let Some(loader) = self
            .services
            .get::<dsh_vendor_loader::units::u101b::activation::LoaderService>("loader")
        {
            self.options.crashing.mark(&loader);
        }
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
    let mut composition = compose_rows(options)?;
    options.profile_rows.note(&composition.tree.entries);
    if let Some(saved) = &options.saved_settings {
        dsh_app_web::backend::merge_saved_plugin_settings(saved, &mut composition.tree.entries);
    }
    options.crashing.hold_back(&mut composition.tree.entries);
    crate::telemetry_mode::apply(&mut composition.tree.entries);
    Ok(composition)
}

fn compose_rows(options: &RuntimeBootOptions) -> Result<Composition> {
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
/// and tree diagnostics, and the plugin worker's idle stop), which differ per
/// launch and never reach the composition, so they stay out of the
/// composition fingerprint.
fn client_only_variable(name: &str) -> bool {
    name == "DSH_LAUNCH_TRACE"
        || name == WORKER_IDLE_STOP_ENV
        || name == WORKER_IDLE_SECS_ENV
        || (name.starts_with("DSH_NATIVE_") && name != NATIVE_PORTS_ENV)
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


/// `ctx.emit` events of legacy JS rows that the Remote plane forwards to
/// clients (`dsh-api-remotes` forwarded events): the `cordis-host-runner`'s
/// and the schedule row's. With those rows in the worker, these exist only
/// there; the relay re-emits them on the native event plane so the Cordis
/// panel, cards and the Automation tasks page hear them.
const RELAYED_WORKER_EVENTS: [&str; 7] = [
    // The JS schedule row's change notice, which refreshes Automation tasks.
    "schedule/changed",
    "cordis/request-run",
    "cordis/request-run-resolved",
    "cordis/dynamic-package",
    "cordis/dynamic-retract",
    "cordis/inspect-query",
    "cordis/inspect-query-resolved",
];

/// The relayed event name and argument list of one worker notify payload
/// (`{ event, args }`), or `None` when the event is not relayed.
fn relayed_worker_event(notify: &serde_json::Value) -> Option<(&'static str, Vec<serde_json::Value>)> {
    let event = notify.get("event")?.as_str()?;
    let name = RELAYED_WORKER_EVENTS.into_iter().find(|name| *name == event)?;
    let args = notify.get("args")?.as_array()?.clone();
    Some((name, args))
}

/// Re-emit [`RELAYED_WORKER_EVENTS`] from the worker on the native event plane.
fn install_worker_event_relay(bridge: &NodeJsBridge, plane: Arc<dsh_cordis::EventPlane>) {
    bridge.add_notify_listener(Arc::new(move |notify| {
        let Some((name, args)) = relayed_worker_event(&notify) else {
            return;
        };
        if let Err(error) = plane.event::<Vec<serde_json::Value>>(name).emit(&args) {
            tracing::warn!(event = name, error = %error, "relaying a worker event failed");
        }
    }));
}

/// Marks bridge activations failed in the loader projection when their worker
/// dies, then mounts them again in a fresh one. All plugins share the worker,
/// so one uncaught error ends every plugin. The projection is the mirror the
/// client renders: until a plugin runs again it reads as an honest failure
/// instead of a silently live entry whose callbacks no longer exist.
struct WorkerCrashMarker {
    state: std::sync::Mutex<WorkerState>,
    options: RuntimeBootOptions,
    /// Recent exits followed by a restart, at most `WORKER_RESTARTS`.
    exits: std::sync::Mutex<Vec<std::time::Instant>>,
}

/// What a [`WorkerCrashMarker`] can do about an exit.
enum WorkerState {
    /// The profile is being mounted, and goes on in a new worker without the
    /// services of the rows that ran: once it is done, all are mounted again.
    Starting {
        ended: bool,
        /// The rows whose errors ended a worker, with those errors.
        blamed: Vec<(String, String)>,
    },
    Running {
        loader: Arc<dsh_vendor_loader::units::u101b::activation::LoaderService>,
        live: std::sync::Weak<dsh_vendor_loader::units::u101b::LiveLoader>,
    },
}

/// Times the plugins are mounted again within `WORKER_RESTART_WINDOW` when no
/// plugin is known to have caused the exit. After that all of them stay stopped
/// until the next profile reload, such as switching one off.
const WORKER_RESTARTS: usize = 3;
const WORKER_RESTART_WINDOW: std::time::Duration = std::time::Duration::from_secs(300);
/// Lets calls into the ended worker fail before its plugins are disposed.
const WORKER_RESTART_DELAY: std::time::Duration = std::time::Duration::from_millis(500);

impl WorkerCrashMarker {
    /// Record an exit; whether the plugins may be mounted again.
    fn restarts(&self, now: std::time::Instant) -> bool {
        let mut exits = self.exits.lock().expect("worker exits poisoned");
        exits.retain(|exit| now.duration_since(*exit) < WORKER_RESTART_WINDOW);
        if exits.len() >= WORKER_RESTARTS {
            return false;
        }
        exits.push(now);
        true
    }

    /// The profile is mounted. What ended a worker meanwhile is made up for now.
    fn started(
        &self,
        loader: Arc<dsh_vendor_loader::units::u101b::activation::LoaderService>,
        live: &Arc<dsh_vendor_loader::units::u101b::LiveLoader>,
    ) {
        let running = WorkerState::Running { loader: loader.clone(), live: Arc::downgrade(live) };
        let before = std::mem::replace(&mut *self.state.lock().expect("worker state poisoned"), running);
        let WorkerState::Starting { ended: true, blamed } = before else { return };
        live.worker_exited();
        let now = std::time::Instant::now();
        let crash = blamed.into_iter().map(|(row, message)| self.options.crashing.crashed(row, message, now)).last();
        self.restart(&loader, live, &worker_rows(live), crash, now);
    }

    /// Show the rows of the ended worker as failed and mount them in a new one.
    fn restart(
        &self,
        loader: &Arc<dsh_vendor_loader::units::u101b::activation::LoaderService>,
        live: &Arc<dsh_vendor_loader::units::u101b::LiveLoader>,
        entries: &[String],
        crash: Option<Crash>,
        now: std::time::Instant,
    ) {
        // The errors of a known plugin end with leaving it out, so they do not
        // use up the restarts of the others.
        let restart = tokio::runtime::Handle::try_current()
            .ok()
            .filter(|_| crash.is_some() || self.restarts(now));
        let message = if restart.is_some() {
            "plugin worker crashed; the plugin is being started again."
        } else {
            "plugin worker crashed several times; the plugins stay stopped until a plugin is changed or the app restarts."
        };
        for id in entries {
            loader.mark_failure(id, message);
        }
        match &crash {
            Some(Crash::Again { row, message }) => {
                loader.mark_failure(row, message);
                tracing::warn!(plugin = %row, "an uncaught error of this plugin ended the plugin worker");
            }
            Some(Crash::LeftOut { row }) => {
                self.options.crashing.mark(loader);
                tracing::warn!(plugin = %row, "this plugin ended the plugin worker several times: it is left out");
            }
            None => {}
        }
        tracing::warn!(
            entries = entries.len(),
            restarting = restart.is_some(),
            "plugin worker exited: bridge activations marked failed in the loader projection"
        );
        let Some(runtime) = restart else { return };
        let live = Arc::downgrade(live);
        let options = self.options.clone();
        let loader = loader.clone();
        runtime.spawn(async move {
            tokio::time::sleep(WORKER_RESTART_DELAY).await;
            let Some(live) = live.upgrade() else { return };
            let change = match compose(&options) {
                Ok(composition) => live.reconcile(composition.tree.entries).await,
                Err(error) => Err(error),
            };
            options.crashing.mark(&loader);
            match change {
                Ok(change) => {
                    let missing: Vec<&String> =
                        change.reloaded.iter().filter(|id| !change.added.contains(id)).collect();
                    if missing.is_empty() {
                        tracing::info!(plugins = change.reloaded.len(), "plugins mounted again after their worker exited");
                    } else {
                        let warnings: Vec<String> = change
                            .warnings
                            .iter()
                            .map(dsh_vendor_loader::units::u101b::inactive_diagnostic_line)
                            .collect();
                        tracing::warn!(
                            plugins = change.reloaded.len(),
                            ?missing,
                            ?warnings,
                            "plugins mounted again after their worker exited, but not all of them"
                        );
                    }
                }
                Err(error) => tracing::warn!(error = format!("{error:#}"), "mounting the plugins again failed"),
            }
        });
    }
}

#[dsh_prelude::async_trait]
impl JsHostServiceHandler for WorkerCrashMarker {
    async fn call(&self, _service: &str, _params: serde_json::Value) -> Result<Option<serde_json::Value>, String> {
        Ok(None)
    }

    fn worker_exited(&self) {
        let now = std::time::Instant::now();
        let (loader, live) = match &mut *self.state.lock().expect("worker state poisoned") {
            WorkerState::Starting { ended, blamed } => {
                *ended = true;
                blamed.extend(self.options.crashing.blamed(now));
                return;
            }
            WorkerState::Running { loader, live } => (loader.clone(), live.clone()),
        };
        let Some(live) = live.upgrade() else { return };
        let entries = worker_rows(&live);
        // A plugin that did not start may have left something running, and one
        // may end the new worker while it is mounted there again.
        let not_running = live.rows().not_running();
        let crash = self.options.crashing.exited(
            |row| entries.iter().any(|id| id == row) || not_running.iter().any(|note| note.id == row) || live.wants(row),
            now,
        );
        if (entries.is_empty() && crash.is_none()) || !live.worker_exited() {
            return;
        }
        self.restart(&loader, &live, &entries, crash, now);
    }
}

const DESKTOP_ACTIVATION_GRACE: Duration = Duration::from_secs(4);

async fn wait_for_desktop_activation(mut activation: watch::Receiver<bool>, budget: Duration) -> Result<bool> {
    match tokio::time::timeout(budget, activation.wait_for(|open| *open)).await {
        Ok(Ok(_)) => Ok(true),
        Ok(Err(_)) => Err(anyhow!("profile activation demand channel closed")),
        Err(_) => Ok(false),
    }
}

/// Compose and activate one profile. Startup failure is loud and the partially
/// mounted tree is unwound by the loader before this returns an error.
pub async fn boot_profile(options: RuntimeBootOptions) -> Result<RuntimeBoot> {
    ensure!(
        !options.profile_name.is_empty(),
        "profile boot requires a profile name"
    );
    let dir = match &options.profile_directory {
        Some(dir) => dir.clone(),
        None => app_boot::profile_directory(&options.home, &options.profile_name)?,
    };
    dsh_boot_plugin_manager::units::u094b::recover_interrupted_update(&dir).await;
    dsh_app_web::settings_move::move_old_settings(&dir, &options.install_directory).await;
    let probe = app_boot::startup_links::Probe::discover(&dir, &options.home);
    let (checked_links, early_environment) = if probe.has_external() {
        let (checked, environment) = tokio::join!(probe.check(), async { launch_environment(&options) });
        (checked, Some(environment?))
    } else {
        (probe.check().await, None)
    };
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
    let (environment, mut warnings) = match early_environment {
        Some(environment) => environment,
        None => launch_environment(&options)?,
    };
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
    // Ported rows stay opt-in (`DSH_NATIVE_PORTS=1`): 35 legacy modules still
    // read services a ported row makes native-only (`skills`, `web`,
    // `terminals`, `tokenMeter`, ...), and the worker has no projection for
    // them, so binding the rows breaks Agent preset composition and their tools.
    let native_ports = environment
        .values()
        .get(NATIVE_PORTS_ENV)
        .is_some_and(|value| value == "1");
    let ported_rows = if native_ports {
        dsh_app_cli::browser_surface_factories::keep_packaged_forge_together(
            &mut registry,
            &options.install_directory,
            &composition.tree.entries,
        );
        app_boot::register_builtin_factories_with(
            &mut registry,
            app_boot::port::PortWiring {
                // The checkout the harness-development prompt surfaces describe.
                // The oracle derives it from its own module location; the Host
                // install root is the same anchor for a packaged or source launch.
                b2: app_boot::port::B2Wiring {
                    source_root: Some(options.install_directory.clone()),
                    title_host: None,
                },
                ..Default::default()
            },
        )
    } else {
        app_boot::register_builtin_factories_without_ports(&mut registry);
        0
    };
    tracing::info!(
        ported_rows,
        "profile boot: ported rows bound natively"
    );
    let browser_surface_stubs = if options.profile_name == "desktop" {
        dsh_app_web::backend::file_uploads::register_factory(&mut registry);
        dsh_app_web::backend::resume_projection::register_factory(&mut registry);
        // The backend answers for the changes only when it recorded them.
        registry.register_default(
            "@deepseek-ai/dsh-workspace-changes",
            Arc::new(dsh_app_web::workspace_changes::WorkspaceChangesFactory),
        );
        dsh_app_cli::browser_surface_factories::register_desktop_surface_factories(
            &composition.tree.entries,
            &mut registry,
            &options.install_directory,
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
        registry.register_default(
            "@deepseek-ai/dsh-permission-presets",
            Arc::new(DesktopPermissionPresetsFactory),
        );
    }
    if options.profile_name == "desktop" {
        // The desktop Host serves these rows' Remote namespaces natively
        // (job, settings, credentials, workspace, directoryPicker,
        // pluginInventory, messageFeedback), and no worker module consumes
        // their services, so the legacy modules would only occupy the worker.
        for package in DESKTOP_NATIVE_SERVED_ROWS {
            dsh_app_cli::browser_surface_factories::register_host_served_factory(
                &mut registry,
                package,
            );
        }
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
    let remote_services = Arc::new(app_boot::remote_service_bridge::RemoteServiceBridge::default());
    let remote_service_bridge = app_boot::remote_service_bridge::RemoteServiceBridgeProvider {
        bridge: node_bridge.clone(),
        service: remote_services.clone(),
    };
    let plugin_manager_bridge = PluginManagerBridgeProvider {
        bridge: node_bridge.clone(),
    };
    let node_bridge_diet = Arc::new(
        dsh_app_cli::js_bridge_diet::NodeJsBridgeDiet::new(node_bridge.clone())
            .with_lazy_decision_snapshot(lazy_snapshot)
            .with_worker_idle_stop(worker_idle_stop_policy(&options.home)),
    );
    node_bridge_diet.start_lazy_reaper();
    // Before any row activates: auto-review registers Auto while booting.
    node_bridge.add_host_service_handler(Arc::new(PermissionPresetsBridgeHandler));
    for handler in &options.host_services.0 {
        node_bridge.add_host_service_handler(handler.clone());
    }
    // Its own start takes as long as many rows; no plugin runs in it yet.
    let starting = tokio::spawn({
        let bridge = node_bridge.clone();
        async move { bridge.start_ahead().await }
    });
    if let Some(activation) = options.activation.clone() {
        tracing::info!(
            profile = %options.profile_name,
            "profile boot: activation waiting for demand"
        );
        if wait_for_desktop_activation(activation, DESKTOP_ACTIVATION_GRACE).await? {
            tracing::info!(profile = %options.profile_name, "profile boot: activation demanded");
        } else {
            tracing::info!(profile = %options.profile_name, "profile boot: activating without demand");
        }
    }
    let _ = starting.await;
    let bridge: Arc<dyn JsBridge> = node_bridge_diet.clone();
    let facade = JsCompatFacade::new(bridge.clone());
    let permission_presets = permission_preset_composition(&composition, &facade, &scope).await?;
    if let Some(presets) = &permission_presets {
        match crate::desktop_remote::starting_permission_service(presets.clone(), options.saved_settings.as_deref()) {
            Ok(service) => *STARTING_PERMISSION_PRESETS.lock().expect("starting permission presets poisoned") = Some(service),
            Err(error) => tracing::warn!("permission presets are not known while the profile boots: {error}"),
        }
    }
    let install_anchor = install_anchor(&options.install_directory);

    let (exit_sender, exit_requests) = watch::channel(None::<u8>);
    let exit = Arc::new(AppExit(Arc::new(move |code| {
        exit_sender.send_replace(Some(code));
    })));
    let ready = Arc::new(AppReady::default());
    node_bridge.add_host_service_handler(Arc::new(AppReadyHandler(ready.clone())));
    let launcher = Launcher {
        args: options.args.clone(),
        exit,
        ready: Some(ready.clone()),
    };
    let required = options.required_entries.clone().unwrap_or_else(|| {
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
    // One of the plugins may end the worker while the others still start.
    let crashing = options.crashing.clone();
    node_bridge.add_notify_listener(Arc::new(move |notify| {
        crashing.report(&notify, std::time::Instant::now());
    }));
    let crash_marker = Arc::new(WorkerCrashMarker {
        state: std::sync::Mutex::new(WorkerState::Starting { ended: false, blamed: Vec::new() }),
        options: options.clone(),
        exits: std::sync::Mutex::default(),
    });
    node_bridge.add_host_service_handler(crash_marker.clone());
    let mut providers: Vec<&dyn dsh_cordis::Plugin> = vec![
        &session_controller_bridge,
        &session_persistence_bridge,
        &remote_service_bridge,
        &plugin_manager_bridge,
        &plugin_packages,
        &launcher,
        &profile_context_provider,
        &live_profile,
    ];
    // The original has these services in its desktop app only.
    if options.profile_directory.is_some() {
        providers.push(&app_boot::telemetry_stand_ins::TelemetryStandIns);
    }
    let booted = boot_with(
        composition,
        &registry,
        bridge,
        &environment,
        &options.cwd,
        &options.home,
        &required,
        &providers,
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
    if let (Some(approval), Some(agents)) = (
        booted.runtime.get::<ApprovalService>("approval"),
        booted.runtime.get::<LiveAgentRegistry>("agents"),
    ) {
        node_bridge.set_approval_handler(Some(Arc::new(JsApprovalBridgeHandler::new(
            approval,
            (*agents).clone(),
        ))));
    }
    // Profiles for one task run without the credential store.
    if let (Some(agents), Some(subagents)) = (
        booted.runtime.get::<LiveAgentRegistry>("agents"),
        booted
            .runtime
            .get::<NativeSubagentService>("subagents.runtime"),
    ) {
        if let Some(tools) = booted
            .runtime
            .get::<dsh_core_tools::units::u022a::ToolRegistry>("tools")
        {
            install_tool_result_bridge(&node_bridge, &tools);
        }
        let runtime_presets = booted
            .runtime
            .get::<dsh_interaction_permission_presets::units::u006b::PermissionPresetService>(
                "permissionPresets",
            );
        set_runtime_permission_presets(runtime_presets.as_ref());
        dsh_core_tools::units::u022a::js_mirror::set_pre_execute_preset_lookup(Some(Arc::new(
            move |session_id: &str| {
                active_permission_presets()?
                    .current_for(&dsh_core::ids::SessionId::from(session_id.to_owned()))
            },
        )));
        app_boot::agent_plane_bridge::set_agent_preset_registry(
            booted
                .runtime
                .get::<dsh_preset_agent_preset_registry::units::u103b::Registry>("agentPresets")
                .as_ref(),
        );
        install_agent_plane_bridge(
            &node_bridge,
            (*agents).clone(),
            subagents,
            booted
                .runtime
                .get::<HarnessCredentialService>("credentials"),
            booted.runtime.get("deepseekAuth"),
            booted.runtime.get("sandboxPolicy"),
            booted.runtime.get("approval"),
        );
        if let Some(mirror) = booted
            .runtime
            .get_str::<dsh_cordis::js_bridge::JsToolMirrorService>(
                dsh_cordis::js_bridge::JS_TOOL_MIRROR_SERVICE_KEY,
            )
        {
            app_boot::agent_plane_bridge::install_agent_tool_bridge(
                &node_bridge,
                node_bridge_diet.clone(),
                mirror.0.clone(),
                booted.runtime.get_str(dsh_cordis::js_bridge::JS_COMMAND_MIRROR_SERVICE_KEY),
                (*agents).clone(),
            );
        } else {
            tracing::warn!("no JS tool mirror is composed; agent.ctx tools stay worker-only");
        }
    }
    app_boot::approval_answers::install_approval_answers(&node_bridge, &booted.runtime);
    app_boot::directory_access::install_directory_access(&node_bridge, &booted.runtime);
    app_boot::host_events::install_host_events(&node_bridge, &booted.runtime);
    if let Some(loader) = booted
        .runtime
        .get::<dsh_vendor_loader::units::u101b::activation::LoaderService>("loader")
    {
        let live = booted.runtime.get::<dsh_vendor_loader::units::u101b::LiveLoader>(
            dsh_vendor_loader::units::u101b::LIVE_LOADER_SERVICE_KEY,
        );
        if let Some(live) = &live {
            app_boot::restart_presets_with(live);
            crash_marker.started(loader, live);
        }
    }
    if let Some(plane) = booted
        .runtime
        .get::<dsh_cordis::EventPlane>(dsh_cordis::EVENT_PLANE_SERVICE_KEY)
    {
        install_worker_event_relay(&node_bridge, plane);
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
        remote_services,
        ready,
        exit_requests,
        _checked_links: checked_links,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_cordis::js_bridge::JsServiceValue;

    #[tokio::test]
    async fn desktop_activation_continues_without_a_window_signal() {
        let (_demand, activation) = watch::channel(false);
        let signalled = tokio::time::timeout(
            Duration::from_secs(5),
            wait_for_desktop_activation(activation, Duration::ZERO),
        )
        .await
        .expect("profile activation must not wait indefinitely for the window")
        .unwrap();
        assert!(!signalled);
    }

    #[tokio::test]
    async fn desktop_activation_honors_an_existing_signal() {
        let (_demand, activation) = watch::channel(true);
        assert!(wait_for_desktop_activation(activation, Duration::ZERO).await.unwrap());
    }

    #[tokio::test]
    async fn desktop_activation_preserves_a_closed_channel_error() {
        let (demand, activation) = watch::channel(false);
        drop(demand);
        assert!(wait_for_desktop_activation(activation, Duration::ZERO).await.is_err());
    }

    #[test]
    fn the_worker_passes_on_what_is_relayed() {
        for name in RELAYED_WORKER_EVENTS {
            assert!(dsh_cordis::js_bridge::host_hears(name), "{name}");
        }
    }

    #[test]
    fn only_the_runner_events_are_relayed_with_their_argument_list() {
        let notify = serde_json::json!({
            "event": "cordis/request-run",
            "args": [{ "requestId": "r1", "pluginId": "p" }],
        });
        let (name, args) = relayed_worker_event(&notify).unwrap();
        assert_eq!(name, "cordis/request-run");
        assert_eq!(args, vec![serde_json::json!({ "requestId": "r1", "pluginId": "p" })]);
        for event in ["guard/lateViolation", "settings/document-updated", "cordis/tree"] {
            assert!(relayed_worker_event(&serde_json::json!({ "event": event, "args": [] })).is_none());
        }
        assert!(relayed_worker_event(&serde_json::json!({ "event": "cordis/dynamic-retract" })).is_none());
    }

    #[test]
    fn relayed_events_use_the_forwarded_argument_list_type() {
        // The Remote forwarder registers every forwarded name as `Vec<Value>`;
        // a relay with another payload type would panic the shared plane.
        let plane = Arc::new(dsh_cordis::EventPlane::new());
        for name in RELAYED_WORKER_EVENTS {
            plane.event::<Vec<serde_json::Value>>(name).emit(&Vec::new()).unwrap();
            assert!(dsh_api_remotes::units::u010b::API_REMOTE_FORWARDED_EVENTS
                .iter()
                .any(|entry| entry.event == name));
        }
    }

    #[test]
    fn worker_idle_stop_is_on_unless_the_environment_or_settings_disable_it() {
        let enabled = |settings: serde_json::Value| {
            idle_stop_policy(None, Some(&settings), None).map(|policy| policy.inactive_after.as_secs())
        };
        // The default: five minutes after the app goes inactive, the worker stops.
        assert_eq!(
            idle_stop_policy(None, None, None).map(|policy| policy.inactive_after.as_secs()),
            Some(300)
        );
        assert_eq!(enabled(serde_json::json!({})), Some(300));
        assert_eq!(enabled(serde_json::json!({"idleStop": false})), None);
        assert_eq!(enabled(serde_json::json!({"idleStop": true})), Some(300));
        assert_eq!(
            enabled(serde_json::json!({"idleStop": true, "inactiveSecs": 45})),
            Some(45)
        );
        // A present environment flag wins over the settings document.
        assert_eq!(idle_stop_policy(Some(true), None, None).map(|policy| policy.inactive_after.as_secs()), Some(300));
        assert_eq!(
            idle_stop_policy(Some(false), Some(&serde_json::json!({"idleStop": true})), None),
            None
        );
        assert_eq!(
            idle_stop_policy(Some(true), Some(&serde_json::json!({"inactiveSecs": 45})), Some(7))
                .map(|policy| policy.inactive_after.as_secs()),
            Some(7)
        );
    }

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

    /// The desktop Host boots its plugins with the settings saved from the app.
    #[tokio::test]
    async fn a_desktop_composition_carries_the_saved_plugin_settings() {
        let root =
            std::env::temp_dir().join(format!("dsh-runtime-saved-test-{}", uuid::Uuid::new_v4()));
        let project = root.join("project");
        dsh_host::desktop_runtime::ensure_project_profile(&project).unwrap();
        let saved = serde_json::json!({
            "enabled": true,
            "allowedModels": [{"provider": "cmdcode", "model": "deepseek/deepseek-v4-flash"}],
        });
        const ROW: &str = "subagent-model-selection-settings";
        let mut options = crate::desktop::boot_options(
            Some(root.join("install")),
            Some(project),
            Vec::new(),
        )
        .unwrap();
        let config = |options: &RuntimeBootOptions| {
            let composition = compose(options).expect("embedded desktop profile composes");
            let row = composition.tree.entries.into_iter().find(|entry| entry["id"] == ROW);
            row.expect("the profile mounts the setting")["config"].clone()
        };
        assert_ne!(config(&options), saved);
        options.saved_settings =
            Some(Arc::new(serde_json::json!({ROW: {"value": saved, "revision": 1}})));
        assert_eq!(config(&options), saved);
        let _ = std::fs::remove_dir_all(root);
    }

    /// dsh-agent-connect declares `fileUploads`, which the backend offers once
    /// it is connected.
    #[tokio::test]
    async fn a_plugin_starts_when_the_service_it_waits_for_comes_after_the_start() {
        use dsh_boot_plugin_manager::units::u094b::manager::{PLUGIN_HMR_SERVICE_KEY, PluginHmrFacade};
        use dsh_vendor_loader::units::u101b::{LIVE_LOADER_SERVICE_KEY, LiveLoader, NativeFactory};
        struct Offer<T>(&'static str, Arc<T>);
        #[dsh_prelude::async_trait]
        impl<T: Send + Sync + 'static> dsh_cordis::Plugin for Offer<T> {
            fn name(&self) -> &'static str {
                self.0
            }
            async fn apply(&self, ctx: &dsh_cordis::Context) -> Result<()> {
                Ok(ctx.provide(self.0, self.1.clone())?)
            }
        }
        struct Needs([String; 1]);
        impl NativeFactory for Needs {
            fn required_services(&self) -> &[String] {
                &self.0
            }
            fn create(&self, _: serde_json::Value) -> Result<Arc<dyn dsh_cordis::Plugin>> {
                Ok(Arc::new(Offer("started", Arc::new(()))))
            }
        }
        struct Profile(dsh_cordis::WeakServices, std::sync::atomic::AtomicUsize);
        #[dsh_prelude::async_trait]
        impl PluginHmrFacade for Profile {
            async fn reconcile_profile(
                &self,
                _: &[String],
            ) -> std::result::Result<(Vec<String>, Option<dsh_boot_plugin_manager::units::u094c::types::RestartReason>), String> {
                self.1.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let live = self.0.get::<LiveLoader>(LIVE_LOADER_SERVICE_KEY).unwrap();
                live.reconcile(row()).await.map_err(|error| error.to_string())?;
                Ok((Vec::new(), None))
            }
        }
        fn row() -> Vec<serde_json::Value> {
            vec![serde_json::json!({ "id": "waits", "name": "waits" })]
        }
        let mut registry = app_boot::Registry::default();
        registry.register("waits", Arc::new(Needs(["late".to_owned()]))).unwrap();
        let bridge = Arc::new(dsh_cordis::js_bridge::DisabledJsBridge::default());
        let mut booted = dsh_vendor_loader::units::u101b::activate(row(), &registry, bridge, Default::default(), &[]).await.unwrap();
        let services = booted.runtime.weak_services();
        let profile = Arc::new(Profile(services.clone(), Default::default()));
        let facade: Arc<dyn PluginHmrFacade> = profile.clone();
        booted.runtime.mount(&Offer(PLUGIN_HMR_SERVICE_KEY, Arc::new(facade))).await.unwrap();
        let reloads = || profile.1.load(std::sync::atomic::Ordering::SeqCst);

        start_waiting_plugins(&services).await;
        assert_eq!((services.has("started"), reloads()), (false, 0), "still missing, so nothing is done");
        booted.runtime.mount(&Offer("late", Arc::new(()))).await.unwrap();
        start_waiting_plugins(&services).await;
        assert_eq!((services.has("started"), reloads()), (true, 1));
        start_waiting_plugins(&services).await;
        assert_eq!(reloads(), 1, "nobody waits any more");
        booted.runtime.shutdown().await;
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
        for preset in ["standard", "chat", "ptc", "minimal", "cordis"] {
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
        assert_eq!(early_ids, vec!["standard", "chat", "ptc", "minimal", "cordis"]);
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
                vec!["standard", "chat", "ptc", "minimal", "cordis"],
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

/// Worker owner of `permissionPresets/*`: the legacy auto-review integration
/// registers the Auto preset and switches Sessions through the native
/// permission preset service. Auto requested before the desktop service exists
/// is registered when it is published.
pub struct PermissionPresetsBridgeHandler;

type PresetService = dsh_interaction_permission_presets::units::u006b::PermissionPresetService;

/// The presets until a service that knows the Sessions takes over.
static STARTING_PERMISSION_PRESETS: std::sync::Mutex<Option<Arc<PresetService>>> = std::sync::Mutex::new(None);

/// Auto moves with the presets to the service that takes over.
fn end_starting_permission_presets() {
    let ended = STARTING_PERMISSION_PRESETS.lock().expect("starting permission presets poisoned").take();
    if ended.is_some() {
        AUTO_STATE.lock().expect("auto state poisoned").registration = None;
    }
}

static RUNTIME_PERMISSION_PRESETS: std::sync::Mutex<Option<std::sync::Weak<PresetService>>> =
    std::sync::Mutex::new(None);

struct AutoState {
    wanted: bool,
    registration: Option<dsh_interaction_permission_presets::units::u006b::AutoRegistration>,
}

static AUTO_STATE: std::sync::Mutex<AutoState> = std::sync::Mutex::new(AutoState {
    wanted: false,
    registration: None,
});

fn set_runtime_permission_presets(service: Option<&Arc<PresetService>>) {
    *RUNTIME_PERMISSION_PRESETS
        .lock()
        .expect("runtime permission presets poisoned") = service.map(Arc::downgrade);
    if service.is_some() {
        end_starting_permission_presets();
    }
    sync_auto_registration();
}

fn active_permission_presets() -> Option<Arc<PresetService>> {
    desktop_permission_presets().or_else(|| {
        RUNTIME_PERMISSION_PRESETS
            .lock()
            .expect("runtime permission presets poisoned")
            .as_ref()
            .and_then(std::sync::Weak::upgrade)
    })
    .or_else(|| STARTING_PERMISSION_PRESETS.lock().expect("starting permission presets poisoned").clone())
}

/// Register Auto on the active service while the worker wants it.
fn sync_auto_registration() {
    let mut state = AUTO_STATE.lock().expect("auto state poisoned");
    if !state.wanted {
        state.registration = None;
        return;
    }
    if state.registration.is_some() {
        return;
    }
    if let Some(presets) = active_permission_presets() {
        match presets.register_auto(Arc::new(|| Ok(()))) {
            Ok(registration) => state.registration = Some(registration),
            Err(error) => tracing::warn!(error = %error.0, "auto-review: registering Auto failed"),
        }
    }
}

#[dsh_prelude::async_trait]
impl dsh_cordis::js_bridge::JsHostServiceHandler for PermissionPresetsBridgeHandler {
    async fn call(
        &self,
        service: &str,
        params: dsh_prelude::serde_json::Value,
    ) -> Result<Option<dsh_prelude::serde_json::Value>, String> {
        use dsh_prelude::serde_json::Value;
        let Some(method) = service.strip_prefix("permissionPresets/") else {
            return Ok(None);
        };
        let session_id = || {
            params
                .get("sessionId")
                .and_then(Value::as_str)
                .map(|id| dsh_core::ids::SessionId::from(id.to_owned()))
                .ok_or_else(|| format!("permissionPresets/{method}: missing sessionId"))
        };
        match method {
            "registerAuto" => {
                AUTO_STATE.lock().expect("auto state poisoned").wanted = true;
                sync_auto_registration();
                Ok(Some(Value::Null))
            }
            "unregisterAuto" => {
                AUTO_STATE.lock().expect("auto state poisoned").wanted = false;
                sync_auto_registration();
                Ok(Some(Value::Null))
            }
            "current" => {
                let presets = active_permission_presets().ok_or("permission presets are not ready")?;
                Ok(Some(
                    presets
                        .current_for(&session_id()?)
                        .map(Value::String)
                        .unwrap_or(Value::Null),
                ))
            }
            "set" => {
                let presets = active_permission_presets().ok_or("permission presets are not ready")?;
                let preset = params
                    .get("preset")
                    .and_then(Value::as_str)
                    .ok_or("permissionPresets/set: missing preset")?
                    .to_owned();
                let request = dsh_interaction_permission_presets::units::u006b::types::PermissionPresetSetRequest {
                    session_id: session_id()?,
                    preset,
                };
                let selection = presets
                    .set_preset(&request)
                    .map_err(|error| format!("{error:?}"))?;
                Ok(Some(Value::String(selection.current_value)))
            }
            _ => Ok(None),
        }
    }

    fn call_sync(
        &self,
        service: &str,
        params: &dsh_prelude::serde_json::Value,
    ) -> Option<Result<dsh_prelude::serde_json::Value, String>> {
        use dsh_prelude::serde_json::{Value, json};
        let method = service.strip_prefix("permissionPresets/")?;
        let text = |name: &str| {
            params
                .get(name)
                .and_then(Value::as_str)
                .ok_or_else(|| format!("permissionPresets/{method}: missing {name}"))
        };
        let answer = || {
            let presets = active_permission_presets().ok_or("permission presets are not ready")?;
            match method {
                "catalog" => presets.catalog().map(|catalog| json!(catalog)).map_err(|error| error.0),
                "resolve" => presets.resolve(text("name")?).map(|spec| json!(spec)).map_err(|error| error.0),
                "optionOf" => presets.option_of(text("name")?).map(|option| json!(option)).map_err(|error| error.0),
                "current" => Ok(json!(
                    presets.current_for(&dsh_core::ids::SessionId::from(text("sessionId")?.to_owned()))
                )),
                _ => {
                    let request = dsh_interaction_permission_presets::units::u006b::types::PermissionPresetSetRequest {
                        session_id: dsh_core::ids::SessionId::from(text("sessionId")?.to_owned()),
                        preset: text("preset")?.to_owned(),
                    };
                    presets
                        .set_preset(&request)
                        .map(|selection| json!(selection))
                        .map_err(|error| json!({"code": error.code, "message": error.message}).to_string())
                }
            }
        };
        matches!(method, "catalog" | "resolve" | "optionOf" | "current" | "set").then(answer)
    }

    fn worker_exited(&self) {
        AUTO_STATE.lock().expect("auto state poisoned").wanted = false;
        sync_auto_registration();
    }
}

/// Worker owner of `pluginManager/*`: the worker `pluginManager` projection
/// calls the native manager published under `pluginManager` through its
/// Remote namespace, with the same named arguments and results. Failures cross
/// as the `{code, message, data}` envelope the worker rebuilds into coded errors.
pub struct PluginManagerBridgeHandler {
    services: dsh_cordis::WeakServices,
}

#[dsh_prelude::async_trait]
impl JsHostServiceHandler for PluginManagerBridgeHandler {
    async fn call(
        &self,
        service: &str,
        params: dsh_prelude::serde_json::Value,
    ) -> Result<Option<dsh_prelude::serde_json::Value>, String> {
        use dsh_boot_plugin_manager::units::u094b::manager::{
            PLUGIN_MANAGER_SERVICE_KEY, PluginManager, PluginManagerRemoteNamespace,
        };
        let Some(method) = service.strip_prefix("pluginManager/") else {
            return Ok(None);
        };
        let manager = self
            .services
            .get::<PluginManager>(PLUGIN_MANAGER_SERVICE_KEY)
            .ok_or_else(|| {
                serde_json::json!({
                    "code": "plugin-manager/unavailable",
                    "message": "pluginManager service is not available",
                })
                .to_string()
            })?;
        PluginManagerRemoteNamespace::new(manager)
            .invoke(method, params)
            .await
            .map(Some)
            .map_err(|failure| {
                serde_json::json!({
                    "code": failure.code,
                    "message": failure.message,
                    "data": failure.details,
                })
                .to_string()
            })
    }
}

/// Boot provider installing [`PluginManagerBridgeHandler`] with a weak view of
/// the root service table, where the `pluginManager` row publishes its service.
struct PluginManagerBridgeProvider {
    bridge: Arc<NodeJsBridge>,
}

#[dsh_prelude::async_trait]
impl dsh_cordis::Plugin for PluginManagerBridgeProvider {
    fn name(&self) -> &'static str {
        "plugin-manager-bridge"
    }

    async fn apply(&self, ctx: &dsh_cordis::Context) -> Result<()> {
        self.bridge.add_host_service_handler(Arc::new(PluginManagerBridgeHandler {
            services: ctx.weak_services(),
        }));
        Ok(())
    }
}

static DESKTOP_PERMISSION_PRESETS: std::sync::Mutex<
    Option<std::sync::Weak<dsh_interaction_permission_presets::units::u006b::PermissionPresetService>>,
> = std::sync::Mutex::new(None);

/// Publish the preset service that answers the desktop `permissionPresets`
/// Remotes; the worker bridge and tool-call preset facts use it so Auto is
/// registered on the catalog the client reads.
pub(crate) fn set_desktop_permission_presets(
    service: &Arc<dsh_interaction_permission_presets::units::u006b::PermissionPresetService>,
) {
    *DESKTOP_PERMISSION_PRESETS
        .lock()
        .expect("desktop permission presets poisoned") = Some(Arc::downgrade(service));
    end_starting_permission_presets();
    sync_auto_registration();
}

fn desktop_permission_presets()
-> Option<Arc<dsh_interaction_permission_presets::units::u006b::PermissionPresetService>> {
    DESKTOP_PERMISSION_PRESETS
        .lock()
        .expect("desktop permission presets poisoned")
        .as_ref()
        .and_then(std::sync::Weak::upgrade)
}

/// Desktop `permissionPresets` key published by the permission row. The
/// desktop Host composes the real service outside the plugin runtime; this
/// handle satisfies injections such as auto-review's, and worker calls reach
/// the real service through [`PermissionPresetsBridgeHandler`].
pub struct DesktopPermissionPresetsHandle;

/// Legacy rows the desktop Host replaces with native Remote handlers and
/// whose services no worker module reads.
///
/// A row with a real `NativeFactory` must never appear here: `register_default`
/// keeps the first registration, so the no-op stub would discard the port. The
/// projection runtime registers `sessionStats` itself
/// (`SessionProjectionRuntime::register_ready_units`), and `message-quotes` is
/// implemented entirely in the app crate (`app/quotes.rs`), so both are served
/// outside the plugin runtime with no factory to shadow.
/// The read-aloud bundle's three Host rows are served by `read_aloud/host.rs`.
const DESKTOP_NATIVE_SERVED_ROWS: [&str; 13] = [
    "@deepseek-ai/dsh-api-job-controller",
    // Plugins reach the Host's controller through `session_controller_bridge`.
    "@deepseek-ai/dsh-api-session-controller",
    "@deepseek-ai/dsh-api-settings-controller",
    // Plugins reach the Host's terminals through `remote_service_bridge`.
    "@deepseek-ai/dsh-api-terminal-controller",
    "@deepseek-ai/dsh-api-workspace-controller",
    "@deepseek-ai/dsh-host-plugin-inventory",
    "@deepseek-ai/dsh-message-feedback",
    "@deepseek-ai/dsh-session-stats",
    "@deepseek-ai/dsh-message-quotes",
    "@deepseek-ai/dsh-text-to-speech",
    "@deepseek-ai/dsh-text-to-speech-deepseek",
    "@deepseek-ai/dsh-read-aloud",
    // Screen-only rows of optional bundles the desktop client draws natively. A row that is not in the profile at
    // startup gets no screen-only stub, so switching its bundle on live would leave the row failed. The Connectors
    // row is not one: its main entry is the Host `connectors` service the native tab calls.
    "@deepseek-ai/dsh-client-ui-read-aloud",
];

struct DesktopPermissionPresetsFactory;

impl dsh_boot_app_boot::units::u093a::NativeFactory for DesktopPermissionPresetsFactory {
    fn required_services(&self) -> &[String] {
        &[]
    }

    fn defers_config_interpolation(&self) -> bool {
        // The desktop Host reads this row's config itself.
        true
    }

    fn create(
        &self,
        _config: dsh_prelude::serde_json::Value,
    ) -> anyhow::Result<Arc<dyn dsh_cordis::Plugin>> {
        Ok(Arc::new(DesktopPermissionPresetsPlugin))
    }
}

struct DesktopPermissionPresetsPlugin;

#[dsh_prelude::async_trait]
impl dsh_cordis::Plugin for DesktopPermissionPresetsPlugin {
    fn name(&self) -> &'static str {
        "@deepseek-ai/dsh-permission-presets"
    }

    async fn apply(&self, ctx: &dsh_cordis::Context) -> anyhow::Result<()> {
        ctx.provide("permissionPresets", Arc::new(DesktopPermissionPresetsHandle))?;
        Ok(())
    }
}
