//! Composition-root glue between the native Host process and the migrated
//! Cordis profile boot stack.
//!
//! Oracle: `apps/cli/src/profile-boot.ts` and `apps/desktop-host/src/index.ts`.
//! This module deliberately owns no plugin behavior. It resolves launch facts,
//! composes the profile patch layers in oracle order, supplies launcher-owned
//! services, activates the tree through the canonical loader, and keeps the
//! booted runtime alive for exactly the Host lifetime.

use dsh_api_gateway::{
    AbortSignal, GatewayErrorCode, Interactions, InvokeRemoteRequest, MethodRegistration,
    PeerScope, RemoteError, RemoteMethod, RemoteReply, TypertGateway, unary::parse_remote_call,
};
use dsh_boot_app_boot::units::u093a::{
    self as app_boot, Booted, ComposeProfile, Composition, LaunchEnvironment, LegacyModule,
    LegacyResolver, Platform, Registry, boot_with, compose_profile, embedded_bundle_patches,
    environment, load_overlay_patches, required_startup_entry_ids,
    subagent_service::NativeSubagentService,
};
use dsh_boot_cmdline::units::u100a::{AppExit, AppReady, Launcher};
use dsh_boot_plugin_manager::units::u094b::manager::{
    PluginManagerNativeFactory, PluginManagerProfileContext, PluginManagerProfileContextProvider,
};
use dsh_boot_plugin_manager::units::u094c::tools::PluginManagerToolNativeFactory;
use dsh_cordis::js_bridge::{
    EvalScope, JsBridge, JsCompatFacade, JsHostServiceHandler, NodeJsBridge, NodeJsBridgeConfig,
};
use dsh_cordis::{
    Context as CordisContext, EVENT_PLANE_SERVICE_KEY, EventPlane, Plugin, WeakServices,
};
use dsh_core::events::EventEnvelope;
use dsh_core::ids::SessionId;
use dsh_core::session_header::SessionHeader;
use dsh_core_agent::LiveAgentRegistry;
use dsh_core_session::units::u023a::{LiveSession, SessionStore};
use dsh_credentials_credentials::units::u007a::{CredentialKey, CredentialProvider, CredentialRef};
use dsh_interaction_user_approval::units::u009c::{ApprovalService, JsApprovalBridgeHandler};
use dsh_llm_llm_pi_ai::units::u084a::auth::HarnessCredentialService;
use dsh_prelude::anyhow::{Context as _, Result, anyhow, ensure};
use dsh_session_session_persistence::{
    ParentForkSource, SessionAccess, SessionHandle, SessionPersistenceCreateOptions,
    SessionPersistenceService,
};
use dsh_settings_settings::units::u041a::{
    PresentationDisposer, PresentationOwner, SettingsDescribeOptions, SettingsForms,
    SettingsPresentation,
};
use dsh_util_package_manifest::{runtime_primary_anchor, runtime_resolution_anchors};
use dsh_vendor_include::units::u102a as include;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, Mutex},
    time::Duration,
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
/// Explicit environment wins; otherwise runtime ancestors of the executable
/// and cwd are inspected for the package runtime. When no marker exists, the
/// executable-side anchor is returned so subsequent package reads fail against
/// the real launch location rather than a build-time checkout path.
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
    for anchor in runtime_resolution_anchors() {
        if has_runtime(&anchor) {
            return anchor;
        }
    }
    runtime_primary_anchor()
}

/// The installation anchor is a package.json file. Packaged runtimes normally
/// carry `node_modules/@deepseek-ai/dsh/package.json`; a source checkout uses
/// `apps/cli/package.json` when present.
pub fn install_anchor(install_directory: &Path) -> PathBuf {
    let packaged = install_directory.join("node_modules/@deepseek-ai/dsh/package.json");
    if packaged.is_file() {
        return packaged;
    }
    let source = install_directory.join("apps/cli/package.json");
    if source.is_file() {
        return source;
    }
    install_directory.join("package.json")
}

fn export_target(value: &serde_json::Value) -> Option<&str> {
    match value {
        serde_json::Value::String(target) => Some(target),
        serde_json::Value::Object(conditions) => ["import", "node", "default"]
            .iter()
            .find_map(|key| conditions.get(*key).and_then(export_target)),
        _ => None,
    }
}

/// Resolve one package or package subpath through its package.json exports.
/// The oracle intercepts Node resolution with the immutable runtime package
/// table; the Node compatibility worker cannot intercept nested imports, so
/// the admission boundary resolves the entrypoint explicitly and Node's real
/// package-local links resolve nested dependencies.
fn package_entrypoint(package_dir: &Path, package_root: &str, name: &str) -> Result<PathBuf> {
    let manifest_path = package_dir.join("package.json");
    let manifest: serde_json::Value = serde_json::from_slice(
        &std::fs::read(&manifest_path)
            .with_context(|| format!("read {}", manifest_path.display()))?,
    )
    .with_context(|| format!("parse {}", manifest_path.display()))?;
    let suffix = name
        .strip_prefix(package_root)
        .expect("package root is a prefix");
    ensure!(
        suffix.is_empty() || suffix.starts_with('/'),
        "invalid package subpath {name:?}"
    );
    let export_key = if suffix.is_empty() {
        ".".to_owned()
    } else {
        format!(".{suffix}")
    };
    let exports = manifest.get("exports");
    let target = exports
        .and_then(|exports| exports.get(&export_key))
        .and_then(export_target)
        .or_else(|| {
            if suffix.is_empty() {
                manifest.get("main").and_then(serde_json::Value::as_str)
            } else {
                None
            }
        })
        .ok_or_else(|| anyhow!("package {package_root} exports no entry {export_key}"))?;
    ensure!(
        target.starts_with("./") && !target.split('/').any(|part| part == ".."),
        "package {package_root} export {export_key} is not a package-local file"
    );
    let path = package_dir.join(target.strip_prefix("./").expect("checked prefix"));
    ensure!(
        path.is_file(),
        "package {package_root} entry {} does not exist",
        path.display()
    );
    Ok(path)
}

fn valid_package_root(name: &str) -> Option<String> {
    let valid_part = |part: &str| {
        !part.is_empty()
            && part != "."
            && part != ".."
            && part
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"-._~".contains(&byte))
    };
    if let Some(scoped) = name.strip_prefix('@') {
        let mut parts = scoped.split('/');
        let scope = parts.next()?;
        let package = parts.next()?;
        (valid_part(scope) && valid_part(package)).then(|| format!("@{scope}/{package}"))
    } else {
        let package = name.split('/').next()?;
        valid_part(package).then(|| package.to_owned())
    }
}

/// Filesystem-backed admission for legacy modules. Native factories always win;
/// this resolver exists only so unmigrated product plugins fail or run at one
/// explicit compatibility boundary instead of being silently skipped.
struct RuntimeLegacyResolver {
    install_directory: PathBuf,
    profile_directory: PathBuf,
    packages: HashMap<String, PathBuf>,
}

impl LegacyResolver for RuntimeLegacyResolver {
    fn resolve(&self, _id: &str, name: &str) -> Result<Option<LegacyModule>> {
        if name.starts_with("file://")
            || name.starts_with("./")
            || name.starts_with("../")
            || Path::new(name).is_absolute()
        {
            return Ok(Some(LegacyModule {
                specifier: name.to_owned(),
                base_url: None,
            }));
        }
        if name.starts_with("@deepseek-ai/") && app_boot::legacy_admission(name).is_none() {
            return Err(anyhow!(
                "first-party plugin {name:?} has no native factory and no explicit compatibility admission"
            ));
        }
        let Some(package_root) = valid_package_root(name) else {
            return Ok(None);
        };
        if let Some(package_dir) = self.packages.get(&package_root) {
            let entrypoint = package_entrypoint(package_dir, &package_root, name)?;
            return Ok(Some(LegacyModule {
                specifier: entrypoint.display().to_string(),
                base_url: Some(package_dir.display().to_string()),
            }));
        }
        let source_cli = self.install_directory.join("apps/cli");
        for base in [
            self.profile_directory.clone(),
            self.install_directory.clone(),
            source_cli,
        ] {
            if base
                .join("node_modules")
                .join(&package_root)
                .join("package.json")
                .is_file()
            {
                return Ok(Some(LegacyModule {
                    specifier: name.to_owned(),
                    base_url: Some(base.display().to_string()),
                }));
            }
        }
        if package_root.starts_with("@deepseek-ai/") {
            return Err(anyhow!(
                "cannot resolve product plugin package {package_root:?} from {} or {}",
                self.install_directory.display(),
                self.profile_directory.display()
            ));
        }
        Ok(None)
    }
}

const LEGACY_PAYLOAD_MATERIALIZER: &str = include_str!("assets/legacy-payload-materializer.mjs");

struct LegacyPayloadLock(PathBuf);

impl Drop for LegacyPayloadLock {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir(&self.0);
    }
}

fn legacy_payload_lock(parent: &Path) -> Result<LegacyPayloadLock> {
    let lock = parent.join(".materialize.lock");
    for _ in 0..12_000 {
        match std::fs::create_dir(&lock) {
            Ok(()) => return Ok(LegacyPayloadLock(lock)),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(error) => {
                return Err(error).with_context(|| format!("create {}", lock.display()));
            }
        }
    }
    Err(anyhow!(
        "timed out waiting for legacy payload materialization lock {}",
        lock.display()
    ))
}

/// Materialize the admitted legacy workspace payload selected by the composed
/// inventory. Packaged installations already carry compiled packages; source
/// checkouts do not, so the compatibility boundary builds the same ESM package
/// shape once per immutable source fingerprint below the Harness home.
fn materialize_legacy_payload(
    install_directory: &Path,
    home: &Path,
    entries: &[String],
) -> Result<Option<Vec<(String, PathBuf, Option<String>)>>> {
    if entries.is_empty()
        || !install_directory.join("packages").is_dir()
        || !install_directory.join("vendor").is_dir()
    {
        return Ok(None);
    }
    let output_parent = home.join("legacy-plugin-payload");
    std::fs::create_dir_all(&output_parent)
        .with_context(|| format!("create {}", output_parent.display()))?;
    let _lock = legacy_payload_lock(&output_parent)?;
    let script_path = output_parent.join("legacy-payload-materializer.mjs");
    std::fs::write(&script_path, LEGACY_PAYLOAD_MATERIALIZER)
        .with_context(|| format!("write {}", script_path.display()))?;
    let installation_package =
        std::fs::read_to_string(install_directory.join("apps/cli/package.json"))
            .ok()
            .and_then(|source| serde_json::from_str::<serde_json::Value>(&source).ok())
            .and_then(|manifest| manifest.get("name")?.as_str().map(str::to_owned))
            .unwrap_or_else(|| "@deepseek-ai/dsh".to_owned());
    let config = serde_json::json!({
        "sourceRoot": install_directory,
        "outputParent": output_parent,
        "entries": entries,
        "installationPackage": installation_package,
    });
    let config_path = output_parent.join("legacy-payload-materializer.config.json");
    std::fs::write(&config_path, serde_json::to_vec(&config)?)
        .with_context(|| format!("write {}", config_path.display()))?;
    let node = std::env::var_os("DSH_NODE_EXECUTABLE")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("node"));
    let output = Command::new(&node)
        .arg(&script_path)
        .arg(&config_path)
        .output()
        .with_context(|| format!("spawn {}", node.display()))?;
    if !output.status.success() {
        return Err(anyhow!(
            "legacy payload materialization failed: {}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    let stdout = String::from_utf8(output.stdout).context("materializer stdout is not utf-8")?;
    let line = stdout
        .lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .ok_or_else(|| anyhow!("legacy payload materializer produced no report"))?;
    let report: serde_json::Value = serde_json::from_str(line)
        .with_context(|| format!("parse legacy payload materializer report {line:?}"))?;
    if let Some(missing) = report
        .get("missing")
        .and_then(serde_json::Value::as_array)
        .filter(|missing| !missing.is_empty())
    {
        return Err(anyhow!(
            "legacy payload materialization could not resolve source modules: {}",
            serde_json::to_string(missing)?
        ));
    }
    let packages = report
        .get("packages")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| anyhow!("legacy payload materializer report has no packages"))?
        .iter()
        .filter_map(|package| {
            let name = package.get("name")?.as_str()?.to_owned();
            let dir = PathBuf::from(package.get("dir")?.as_str()?);
            let version = package
                .get("version")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned);
            Some((name, dir, version))
        })
        .collect::<Vec<_>>();
    Ok(Some(packages))
}

fn collect_admitted_legacy_names(values: &[serde_json::Value], output: &mut BTreeSet<String>) {
    fn walk(value: &serde_json::Value, output: &mut BTreeSet<String>) {
        match value {
            serde_json::Value::Array(items) => {
                for item in items {
                    walk(item, output);
                }
            }
            serde_json::Value::Object(object) => {
                if let Some(name) = object.get("name").and_then(serde_json::Value::as_str)
                    && app_boot::legacy_admission(name).is_some()
                {
                    output.insert(name.to_owned());
                }
                for child in object.values() {
                    walk(child, output);
                }
            }
            _ => {}
        }
    }
    for value in values {
        walk(value, output);
    }
}

fn overlay_materialized_payload(
    resolution: &mut app_boot::RuntimeResolution,
    install_anchor: &Path,
    packages: &[(String, PathBuf, Option<String>)],
) {
    let mut entries = resolution
        .entries
        .drain(..)
        .map(|entry| (entry.name.clone(), entry))
        .collect::<BTreeMap<_, _>>();
    for (name, package_dir, version) in packages {
        entries.insert(
            name.clone(),
            app_boot::RuntimeResolutionEntry {
                name: name.clone(),
                package_dir: package_dir.clone(),
                version: version.clone(),
                declarer: install_anchor.to_path_buf(),
                scope: app_boot::profile::RuntimeResolutionScope::Installation,
            },
        );
    }
    resolution.entries = entries.into_values().collect();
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
fn write_resolution_loader(
    home: &Path,
    resolution: &app_boot::RuntimeResolution,
) -> Result<PathBuf> {
    let entries = resolution
        .entries
        .iter()
        .map(|entry| {
            (
                entry.name.clone(),
                serde_json::json!({
                    "packageDir": entry.package_dir.to_string_lossy(),
                    "declarer": entry.declarer.to_string_lossy(),
                    "scope": entry.scope,
                }),
            )
        })
        .collect::<BTreeMap<_, _>>();
    let resolution_json = serde_json::to_string(&serde_json::json!({
        "profilesDir": resolution.profiles_dir.to_string_lossy(),
        "profileDir": resolution.profile_dir.as_ref().map(|path| path.to_string_lossy()),
        "localPackageNames": resolution.local_package_names,
        "entries": entries,
        "linkedRoots": resolution.linked_roots.iter().map(|root| serde_json::json!({
            "name": root.name,
            "realPath": root.real_path.to_string_lossy(),
        })).collect::<Vec<_>>(),
    }))?;
    let source = r#"import { createRequire } from 'node:module';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { dirname, join, sep } from 'node:path';
import { existsSync, readFileSync, realpathSync, statSync } from 'node:fs';

const runtimeResolution = __RUNTIME_RESOLUTION_JSON__;
const packages = new Map(Object.entries(runtimeResolution.entries));
const localPackageNames = new Set(runtimeResolution.localPackageNames);
const requires = new Map();
const manifests = new Map();

function packageRoot(specifier) {
  if (specifier.startsWith('@')) {
    const parts = specifier.split('/');
    return parts.length >= 2 ? parts.slice(0, 2).join('/') : specifier;
  }
  return specifier.split('/')[0];
}

function isBare(specifier) {
  return !specifier.startsWith('node:')
    && !specifier.startsWith('file:')
    && !specifier.startsWith('./')
    && !specifier.startsWith('../')
    && !specifier.startsWith('/')
    && !specifier.startsWith('#')
    && !/^[A-Za-z]:[\\/]/.test(specifier);
}

function trailing(path) {
  return path.endsWith(sep) ? path : `${path}${sep}`;
}

function canonical(path) {
  try {
    return realpathSync(path);
  } catch {
    return path;
  }
}

function manifest(dir) {
  let value = manifests.get(dir);
  if (!value) {
    value = JSON.parse(readFileSync(join(dir, 'package.json'), 'utf8'));
    manifests.set(dir, value);
  }
  return value;
}

function conditionalTarget(value) {
  if (typeof value === 'string') return value;
  if (Array.isArray(value)) {
    for (const item of value) {
      const nested = conditionalTarget(item);
      if (nested) return nested;
    }
    return undefined;
  }
  if (!value || typeof value !== 'object') return undefined;
  for (const key of Object.keys(value)) {
    if (key === 'types') continue;
    if (key === 'node' || key === 'import' || key === 'default') {
      const nested = conditionalTarget(value[key]);
      if (nested) return nested;
    }
  }
  return undefined;
}

function exportTarget(exportsField, subpath) {
  if (typeof exportsField === 'string' || Array.isArray(exportsField)) {
    return subpath === '.' ? conditionalTarget(exportsField) : undefined;
  }
  if (!exportsField || typeof exportsField !== 'object') return undefined;
  if (!Object.keys(exportsField).some((key) => key.startsWith('.'))) {
    return subpath === '.' ? conditionalTarget(exportsField) : undefined;
  }
  const exact = conditionalTarget(exportsField[subpath]);
  if (exact) return exact;
  for (const [pattern, replacement] of Object.entries(exportsField)) {
    if (!pattern.includes('*')) continue;
    const [prefix, suffix] = pattern.split('*');
    if (!subpath.startsWith(prefix) || !subpath.endsWith(suffix)) continue;
    const star = subpath.slice(prefix.length, subpath.length - suffix.length);
    const target = conditionalTarget(replacement);
    if (typeof target === 'string') return target.replaceAll('*', star);
  }
  return undefined;
}

function resolveAsEsm(specifier, dir) {
  const root = packageRoot(specifier);
  const subpath = specifier === root ? '.' : `.${specifier.slice(root.length)}`;
  const packageManifest = manifest(dir);
  let target = exportTarget(packageManifest.exports, subpath);
  if (!target && subpath === '.') target = packageManifest.main;
  if (typeof target === 'string' && target.startsWith('./')) {
    const file = join(dir, target.slice(2));
    if (existsSync(file)) return file;
  }
  if (!packageManifest.exports && subpath !== '.') {
    const file = join(dir, subpath.slice(2));
    for (const candidate of [file, `${file}.js`, `${file}.mjs`, join(file, 'index.js'), join(file, 'index.mjs')]) {
      if (existsSync(candidate)) return candidate;
    }
  }
  return undefined;
}

function parentFile(parentURL) {
  if (!parentURL || !parentURL.startsWith('file:')) return undefined;
  try {
    return fileURLToPath(parentURL);
  } catch {
    return undefined;
  }
}

function profileLayer(parent) {
  const profilesPrefix = trailing(canonical(runtimeResolution.profilesDir));
  const canonicalParent = canonical(parent);
  if (!canonicalParent.startsWith(profilesPrefix)) return undefined;
  const rest = canonicalParent.slice(profilesPrefix.length);
  const profileName = rest.split(sep)[0];
  if (!profileName) return undefined;
  const profileDir = join(canonical(runtimeResolution.profilesDir), profileName);
  const activeDir = runtimeResolution.profileDir ? canonical(runtimeResolution.profileDir) : undefined;
  return {
    localPrefix: trailing(profileDir),
    active: activeDir !== undefined && canonical(profileDir) === activeDir,
  };
}

function localPackageCandidate(searchPath, name) {
  const candidate = join(searchPath, name);
  const stat = statSync(candidate, { throwIfNoEntry: false });
  return stat?.isDirectory() === true ? candidate : undefined;
}

function hasLocalProfileCandidate(specifier, parent, layer) {
  const name = packageRoot(specifier);
  const searchPaths = createRequire(parent).resolve.paths(name) || [];
  for (const searchPath of searchPaths) {
    if (!searchPath.startsWith(layer.localPrefix)) break;
    if (localPackageCandidate(searchPath, name)) return true;
  }
  return false;
}

function selfReferenceName(parent) {
  let current = dirname(parent);
  while (true) {
    const manifestPath = join(current, 'package.json');
    if (existsSync(manifestPath)) {
      try {
        const packageManifest = JSON.parse(readFileSync(manifestPath, 'utf8'));
        return typeof packageManifest.name === 'string' && packageManifest.exports != null
          ? packageManifest.name
          : false;
      } catch {
        return false;
      }
    }
    if (basenameIsNodeModules(current)) return false;
    const next = dirname(current);
    if (next === current) return false;
    current = next;
  }
}

function basenameIsNodeModules(path) {
  return path.split(sep).pop() === 'node_modules';
}

function interceptionResolution(specifier, entry) {
  const dir = entry.packageDir;
  try {
    const resolved = resolveAsEsm(specifier, dir);
    if (resolved) return { url: pathToFileURL(resolved).href, shortCircuit: true };
  } catch {}
  try {
    let req = requires.get(dir);
    if (!req) {
      req = createRequire(join(dir, 'package.json'));
      requires.set(dir, req);
    }
    const resolved = req.resolve(specifier);
    if (existsSync(resolved)) return { url: pathToFileURL(resolved).href, shortCircuit: true };
  } catch {}
  return undefined;
}

function linkedRootInterception(specifier, parent) {
  const root = runtimeResolution.linkedRoots.find((candidate) => canonical(parent).startsWith(trailing(canonical(candidate.realPath))));
  if (!root) return undefined;
  const name = packageRoot(specifier);
  const entry = packages.get(name);
  if (!entry) return undefined;
  const searchPaths = createRequire(parent).resolve.paths(name) || [];
  for (const searchPath of searchPaths) {
    const directory = dirname(searchPath);
    const manifestPath = join(directory, 'package.json');
    if (existsSync(manifestPath)) {
      try {
        const packageManifest = JSON.parse(readFileSync(manifestPath, 'utf8'));
        if (packageManifest.peerDependencies && Object.hasOwn(packageManifest.peerDependencies, name)) {
          return interceptionResolution(specifier, entry);
        }
      } catch {}
    }
    if (localPackageCandidate(searchPath, name)) return undefined;
  }
  return undefined;
}

export async function resolve(specifier, context, nextResolve) {
  if (!isBare(specifier)) return nextResolve(specifier, context);
  const parent = parentFile(context.parentURL);
  if (!parent) return nextResolve(specifier, context);
  const name = packageRoot(specifier);
  const layer = profileLayer(parent);
  if (layer) {
    if (selfReferenceName(parent) === name) return nextResolve(specifier, context);
    if (layer.active && localPackageNames.has(name)) return nextResolve(specifier, context);
    if (hasLocalProfileCandidate(specifier, parent, layer)) return nextResolve(specifier, context);
    const entry = packages.get(name);
    if (entry && (entry.scope === 'installation' || layer.active)) {
      const resolved = interceptionResolution(specifier, entry);
      if (resolved) return resolved;
    }
    return nextResolve(specifier, context);
  }
  const linked = linkedRootInterception(specifier, parent);
  if (linked) return linked;
  return nextResolve(specifier, context);
}
"#.replace("__RUNTIME_RESOLUTION_JSON__", &resolution_json);
    let path = home.join("legacy-runtime-resolution-loader.mjs");
    std::fs::write(&path, source).with_context(|| format!("write {}", path.display()))?;
    Ok(path)
}

fn bridge_with_loader(loader: Option<&Path>, expose_internals: bool) -> Arc<NodeJsBridge> {
    let mut config = NodeJsBridgeConfig::default();
    if let Some(node) = std::env::var_os("DSH_NODE_EXECUTABLE").filter(|value| !value.is_empty()) {
        config.node_bin = PathBuf::from(node);
    }
    if expose_internals {
        // The oracle desktop shell launches its Host Node process with
        // `--expose-internals`; legacy Host plugins run in this worker and
        // observe the same module-system capability there.
        config.node_args.push("--expose-internals".into());
    }
    if let Some(loader) = loader {
        config.node_args.push("--experimental-loader".into());
        config.node_args.push(loader.to_string_lossy().into_owned());
    }
    Arc::new(NodeJsBridge::new(config))
}

#[cfg(test)]
fn bridge() -> Arc<NodeJsBridge> {
    bridge_with_loader(None, false)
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
    let mut legacy_entry_names = BTreeSet::new();
    collect_admitted_legacy_names(&composition.tree.entries, &mut legacy_entry_names);
    let legacy_entries = legacy_entry_names.into_iter().collect::<Vec<_>>();
    tracing::info!(
        legacy_entries = legacy_entries.len(),
        "profile boot: materializing legacy payload"
    );
    let materialized =
        materialize_legacy_payload(&options.install_directory, &options.home, &legacy_entries)?;
    tracing::info!(
        packages = materialized.as_ref().map_or(0, Vec::len),
        "profile boot: legacy payload settled"
    );

    let install_anchor = install_anchor(&options.install_directory);
    let resolution_profile = app_boot::profile::load_profile_directory(
        "dsh",
        &composition.directory,
        &install_anchor,
        true,
    )
    .map_err(|message| anyhow!(message))?;
    let mut resolution = app_boot::profile::create_runtime_resolution(
        &install_anchor,
        Some(&resolution_profile),
        &options.home,
    )
    .map_err(|message| anyhow!(message))?;
    if let Some(materialized) = &materialized {
        overlay_materialized_payload(&mut resolution, &install_anchor, materialized);
    }
    let plugin_packages = dsh_boot_app_boot::units::u093d::PluginPackagesPlugin::new(
        dsh_boot_app_boot::units::u093d::PluginPackagesConfig {
            resolution: Some(resolution.clone()),
        },
    );
    let packages = resolution
        .entries
        .iter()
        .map(|entry| (entry.name.clone(), entry.package_dir.clone()))
        .collect();
    let resolution_loader = write_resolution_loader(&options.home, &resolution)?;
    let node_bridge =
        bridge_with_loader(Some(&resolution_loader), options.profile_name == "desktop");
    let bridge: Arc<dyn JsBridge> = node_bridge.clone();
    let facade = JsCompatFacade::new(bridge.clone());
    let host_agent_plane_slot = Arc::new(Mutex::new(None));
    let host_settings_slot = Arc::new(Mutex::new(None));
    let host_gateway_slot = Arc::new(Mutex::new(None));
    let host_services_slot = Arc::new(Mutex::new(None));
    install_host_service_bridge(
        &node_bridge,
        host_agent_plane_slot.clone(),
        host_settings_slot.clone(),
        host_gateway_slot.clone(),
        host_services_slot.clone(),
    );
    let services_capture = RuntimeServicesCapture {
        slot: host_services_slot,
        bridge: node_bridge.clone(),
    };
    let permission_presets = permission_preset_composition(&composition, &facade, &scope).await?;

    let profile_directory = composition.directory.clone();
    registry.set_legacy_resolver(Arc::new(RuntimeLegacyResolver {
        install_directory: options.install_directory.clone(),
        profile_directory,
        packages,
    }));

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
            &plugin_packages,
            &launcher,
            &profile_context_provider,
            &services_capture,
        ],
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
    *host_settings_slot
        .lock()
        .expect("js settings slot poisoned") = booted.runtime.get::<SettingsForms>("settings");
    *host_gateway_slot.lock().expect("js gateway slot poisoned") =
        booted.runtime.get::<TypertGateway>("typertGateway");
    if let (Some(agents), Some(subagents), Some(credentials)) = (
        booted.runtime.get::<LiveAgentRegistry>("agents"),
        booted
            .runtime
            .get::<NativeSubagentService>("subagents.runtime"),
        booted
            .runtime
            .get::<HarnessCredentialService>("credentials"),
    ) {
        *host_agent_plane_slot
            .lock()
            .expect("js agent plane slot poisoned") = Some(JsAgentPlaneServiceHandler {
            agents: (*agents).clone(),
            subagents: subagents.clone(),
            credentials: credentials.clone(),
        });
        install_agent_plane_mirror(&node_bridge, (*agents).clone(), subagents, credentials);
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
    let session_header =
        dsh_prelude::serde_json::to_value(&header).unwrap_or(dsh_prelude::serde_json::Value::Null);
    dsh_prelude::serde_json::json!({
        "id": agent.id().to_string(),
        "parentSessionId": header.parent_session.as_ref().map(|id| id.to_string()),
        "cwd": header.cwd,
        "origin": header.origin,
        "sessionHeader": session_header,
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
#[derive(Clone)]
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

/// Native half of one worker-owned Typert Remote method. Descriptors and
/// codecs stay in the worker; this facade owns only carrier dispatch and the
/// effect lifetime of the endpoint registration.
struct JsWorkerRemoteMethod {
    endpoint: String,
    callback_id: String,
    bridge: Arc<NodeJsBridge>,
}

#[dsh_prelude::async_trait]
impl RemoteMethod for JsWorkerRemoteMethod {
    async fn invoke(&self, request: InvokeRemoteRequest) -> Result<RemoteReply, RemoteError> {
        let payload = dsh_prelude::serde_json::json!({
            "endpoint": self.endpoint,
            "args": request.args,
        });
        let value = self
            .bridge
            .invoke_service_callback(&self.callback_id, payload)
            .await
            .map_err(|error| RemoteError::internal(error.to_string()))?;
        Ok(RemoteReply::Value(Some(value)))
    }
}

struct JsSubprocessControl {
    child: tokio::process::Child,
    terminate_requested: bool,
    kill_started: bool,
}

struct JsSubprocessState {
    outcome: watch::Receiver<Option<std::result::Result<dsh_prelude::serde_json::Value, String>>>,
    control: Arc<Mutex<JsSubprocessControl>>,
}

/// Host-side owner for worker-spawned child processes. The projection keeps at
/// most 128 live children and every child is owned by one task; removing the
/// entry after `wait` is the RAII endpoint. Output pipes are deliberately not
/// exposed by this narrow compatibility carrier because an unread pipe can
/// deadlock the child; supported registry-plugin runtime actions use inherit.
struct JsRuntimeHostServiceHandler {
    agent_plane: Arc<Mutex<Option<JsAgentPlaneServiceHandler>>>,
    settings: Arc<Mutex<Option<Arc<SettingsForms>>>>,
    gateway: Arc<Mutex<Option<Arc<TypertGateway>>>>,
    bridge: Arc<NodeJsBridge>,
    // Late service lookup captured before activation starts, so worker bridge
    // calls issued DURING activation (the workspace registry's init reads
    // `sessionPersistence.list`, for example) resolve against the live root
    // service view instead of a post-boot slot that activation ordering can
    // never wait on. Weak lookup deliberately does not retain the runtime.
    services: Arc<Mutex<Option<WeakServices>>>,
    // Worker-open session persistence handles keyed by the issued handle id.
    // Bounded because worker object lifetimes cannot be reference-counted
    // across the process boundary: oracle handles release write ownership on
    // close, so the map shrinks on every faithful close and overflow is loud
    // rather than an unbounded leak of single-writer ownership.
    persistence_handles: Mutex<HashMap<String, Arc<tokio::sync::Mutex<Box<dyn SessionHandle>>>>>,
    // Worker presentation registrations are bounded because worker object
    // identities cannot be reference-counted across the process boundary. A
    // profile has far fewer plugin fibers than this fixed seat count; overflow
    // is loud rather than an unbounded map.
    presentations: Mutex<HashMap<String, PresentationDisposer>>,
    // MethodRegistration implements RAII withdrawal. The bounded map is the
    // native mirror of worker fiber ownership: unregistering drops every
    // registration exactly once, and shutdown drops the whole table with this
    // handler rather than retaining worker callbacks or endpoints globally.
    typert_contributions: Mutex<HashMap<String, Vec<MethodRegistration>>>,
    subprocesses: Mutex<HashMap<String, JsSubprocessState>>,
}

/// Maximum simultaneous worker-open persistence handles. Far above any
/// profile's real working set of cold-read handles; exhaustion fails the open
/// loudly instead of leaking write ownership without bound.
const MAX_PERSISTENCE_HANDLES: usize = 256;

fn live_session_facts(sessions: &SessionStore) -> dsh_prelude::serde_json::Value {
    dsh_prelude::serde_json::Value::Array(
        sessions
            .list()
            .iter()
            .map(|session| {
                dsh_prelude::serde_json::json!({
                    "id": session.id().to_string(),
                    "header": session.header(),
                    "inheritedEventCount": u64::from(session.inherited_event_count()),
                })
            })
            .collect(),
    )
}

async fn wait_for_service<T>(slot: &Arc<Mutex<Option<Arc<T>>>>) -> Option<Arc<T>> {
    for _ in 0..1000 {
        if let Some(service) = slot.lock().expect("js host service slot poisoned").clone() {
            return Some(service);
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    None
}

impl JsRuntimeHostServiceHandler {
    async fn call_settings(
        &self,
        method: &str,
        params: dsh_prelude::serde_json::Value,
    ) -> Result<Option<dsh_prelude::serde_json::Value>, String> {
        use dsh_prelude::serde_json::Value;
        let settings = wait_for_service(&self.settings)
            .await
            .ok_or_else(|| "settings service is unavailable".to_owned())?;
        match method {
            "configure" => {
                let owner_id = param_str(&params, "ownerId")
                    .ok_or_else(|| "settings configure requires an owner id".to_owned())?
                    .to_owned();
                let auto = params
                    .get("presentation")
                    .and_then(|presentation| presentation.get("auto"))
                    .and_then(Value::as_bool);
                let disposer = settings
                    .configure(
                        SettingsPresentation { auto },
                        PresentationOwner::new(owner_id.clone()),
                    )
                    .map_err(|error| error.message().to_owned())?;
                let mut presentations = self
                    .presentations
                    .lock()
                    .expect("js settings presentations poisoned");
                if presentations.len() >= 64 {
                    return Err("settings presentation registration capacity exhausted".to_owned());
                }
                presentations.insert(owner_id, disposer);
                Ok(Some(Value::Null))
            }
            "disposeConfigure" => {
                let owner_id = param_str(&params, "ownerId").ok_or_else(|| {
                    "settings presentation disposal requires an owner id".to_owned()
                })?;
                let disposer = self
                    .presentations
                    .lock()
                    .expect("js settings presentations poisoned")
                    .remove(owner_id);
                if let Some(disposer) = disposer {
                    disposer.dispose();
                }
                Ok(Some(Value::Null))
            }
            "replace" | "update" => {
                let ns = param_str(&params, "ns")
                    .ok_or_else(|| "settings write requires a namespace".to_owned())?;
                let section = params
                    .get(if method == "replace" {
                        "section"
                    } else {
                        "values"
                    })
                    .and_then(Value::as_object)
                    .cloned()
                    .ok_or_else(|| "settings write requires an object section".to_owned())?;
                let expected = params.get("expectedRevision").and_then(Value::as_u64);
                if method == "replace" {
                    settings
                        .replace(ns, section, expected)
                        .await
                        .map_err(|error| error.message().to_owned())?;
                } else {
                    settings
                        .update(ns, section, expected)
                        .await
                        .map_err(|error| error.message().to_owned())?;
                }
                Ok(Some(Value::Null))
            }
            "describe" => {
                let redact_secrets = params
                    .get("options")
                    .and_then(|options| options.get("redactSecrets"))
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let descriptors = settings
                    .describe(SettingsDescribeOptions { redact_secrets })
                    .map_err(|error| error.message().to_owned())?;
                Ok(Some(
                    dsh_prelude::serde_json::to_value(descriptors)
                        .map_err(|error| error.to_string())?,
                ))
            }
            "prepareDocument" => Ok(Some(Value::String(
                settings.document_path().to_string_lossy().into_owned(),
            ))),
            _ => Ok(None),
        }
    }

    async fn call_subprocess(
        &self,
        method: &str,
        params: dsh_prelude::serde_json::Value,
    ) -> Result<Option<dsh_prelude::serde_json::Value>, String> {
        use dsh_prelude::serde_json::{Value, json};
        match method {
            "spawn" => {
                let spec = params.get("spec").unwrap_or(&params);
                let argv = spec
                    .get("argv")
                    .and_then(Value::as_array)
                    .ok_or_else(|| "subprocess spawn requires argv".to_owned())?
                    .iter()
                    .map(|value| {
                        value
                            .as_str()
                            .map(str::to_owned)
                            .ok_or_else(|| "subprocess argv entries must be strings".to_owned())
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                let program = argv
                    .first()
                    .cloned()
                    .ok_or_else(|| "subprocess argv is empty".to_owned())?;
                let cwd = spec
                    .get("cwd")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "subprocess spawn requires cwd".to_owned())?;
                let stdio = spec.get("stdio").cloned().unwrap_or_else(|| json!({}));
                for stream in ["stdout", "stderr"] {
                    if stdio.get(stream).and_then(Value::as_str) != Some("inherit") {
                        return Err(format!(
                            "subprocess projection supports only inherit {stream} for runtime actions"
                        ));
                    }
                }
                let mut command = tokio::process::Command::new(program);
                command
                    .args(&argv[1..])
                    .current_dir(cwd)
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::inherit())
                    .stderr(std::process::Stdio::inherit())
                    .kill_on_drop(true);
                if let Some(env) = spec.get("env").and_then(Value::as_object) {
                    for (key, value) in env {
                        if let Some(value) = value.as_str() {
                            command.env(key, value);
                        }
                    }
                }
                let child = command.spawn().map_err(|error| error.to_string())?;
                let process_id = uuid::Uuid::new_v4().to_string();
                let (outcome_tx, outcome_rx) =
                    watch::channel(None::<std::result::Result<Value, String>>);
                let wait_id = process_id.clone();
                let control = Arc::new(Mutex::new(JsSubprocessControl {
                    child,
                    terminate_requested: false,
                    kill_started: false,
                }));
                let task_control = control.clone();
                tokio::spawn(async move {
                    let result = loop {
                        let trial = {
                            let mut control =
                                task_control.lock().expect("js subprocess child poisoned");
                            if control.terminate_requested && !control.kill_started {
                                control.kill_started = true;
                                let _ = control.child.start_kill();
                            }
                            control.child.try_wait()
                        };
                        match trial {
                            Ok(Some(status)) => {
                                break Ok(json!({
                                    "exitCode": status.code(),
                                    "signal": null,
                                }));
                            }
                            Ok(None) => {}
                            Err(error) => break Err(error.to_string()),
                        }
                        tokio::time::sleep(Duration::from_millis(10)).await;
                    };
                    let _ = outcome_tx.send(Some(result));
                });
                {
                    let mut processes = self.subprocesses.lock().expect("js subprocesses poisoned");
                    if processes.len() >= 128 {
                        // The OS child exists before this fallible seat check. Mark it
                        // for termination and let its already-owned supervisor reap it;
                        // dropping the Rust handle here would not be a completion proof.
                        control
                            .lock()
                            .expect("js subprocess child poisoned")
                            .terminate_requested = true;
                        return Err("subprocess projection capacity exhausted".to_owned());
                    }
                    processes.insert(
                        process_id.clone(),
                        JsSubprocessState {
                            outcome: outcome_rx,
                            control,
                        },
                    );
                }
                Ok(Some(json!({ "processId": wait_id })))
            }
            "wait" => {
                let process_id = param_str(&params, "processId")
                    .ok_or_else(|| "subprocess wait requires a process id".to_owned())?
                    .to_owned();
                let mut receiver = self
                    .subprocesses
                    .lock()
                    .expect("js subprocesses poisoned")
                    .get(&process_id)
                    .map(|state| state.outcome.clone())
                    .ok_or_else(|| "unknown subprocess".to_owned())?;
                let result = if let Some(result) = receiver.borrow().clone() {
                    result
                } else {
                    receiver
                        .wait_for(|outcome| outcome.is_some())
                        .await
                        .map_err(|_| "subprocess outcome channel closed".to_owned())?
                        .clone()
                        .expect("wait_for outcome presence")
                };
                self.subprocesses
                    .lock()
                    .expect("js subprocesses poisoned")
                    .remove(&process_id);
                match result {
                    Ok(value) => Ok(Some(value)),
                    Err(error) => Err(error),
                }
            }
            "kill" => {
                let process_id = param_str(&params, "processId")
                    .ok_or_else(|| "subprocess kill requires a process id".to_owned())?;
                if let Some(state) = self
                    .subprocesses
                    .lock()
                    .expect("js subprocesses poisoned")
                    .get(process_id)
                {
                    state
                        .control
                        .lock()
                        .expect("js subprocess child poisoned")
                        .terminate_requested = true;
                }
                Ok(Some(Value::Null))
            }
            _ => Ok(None),
        }
    }

    async fn call_typert(
        &self,
        method: &str,
        params: dsh_prelude::serde_json::Value,
    ) -> Result<Option<dsh_prelude::serde_json::Value>, String> {
        use dsh_prelude::serde_json::Value;
        match method {
            "registerContribution" => {
                let gateway = wait_for_service(&self.gateway)
                    .await
                    .ok_or_else(|| "typertGateway service is unavailable".to_owned())?;
                let registration_id = param_str(&params, "registrationId")
                    .ok_or_else(|| "typert registration requires an id".to_owned())?
                    .to_owned();
                let callback_id = param_str(&params, "callbackId")
                    .ok_or_else(|| "typert registration requires a service callback".to_owned())?
                    .to_owned();
                let invocations = params
                    .get("invocations")
                    .and_then(Value::as_array)
                    .ok_or_else(|| {
                        "typert registration requires invocation descriptors".to_owned()
                    })?;
                let mut acquired = Vec::with_capacity(invocations.len());
                for descriptor in invocations {
                    let namespace = descriptor
                        .get("namespace")
                        .and_then(Value::as_str)
                        .ok_or_else(|| "typert invocation requires a namespace".to_owned())?;
                    let method_name = descriptor
                        .get("method")
                        .and_then(Value::as_str)
                        .ok_or_else(|| "typert invocation requires a method".to_owned())?;
                    let endpoint = format!("{namespace}/{method_name}");
                    let registration = gateway
                        .register(
                            &endpoint,
                            Arc::new(JsWorkerRemoteMethod {
                                endpoint: endpoint.clone(),
                                callback_id: callback_id.clone(),
                                bridge: self.bridge.clone(),
                            }),
                        )
                        .map_err(|error| error.to_string());
                    match registration {
                        Ok(registration) => acquired.push(registration),
                        Err(error) => {
                            drop(acquired);
                            return Err(error);
                        }
                    }
                }
                let mut contributions = self
                    .typert_contributions
                    .lock()
                    .expect("js typert contributions poisoned");
                if contributions.len() >= 128 && !contributions.contains_key(&registration_id) {
                    drop(acquired);
                    return Err("typert contribution registration capacity exhausted".to_owned());
                }
                if contributions.contains_key(&registration_id) {
                    drop(acquired);
                    return Err("duplicate typert contribution registration id".to_owned());
                }
                contributions.insert(registration_id, acquired);
                Ok(Some(Value::Null))
            }
            "unregisterContribution" => {
                let registration_id = param_str(&params, "registrationId")
                    .ok_or_else(|| "typert unregistration requires an id".to_owned())?;
                self.typert_contributions
                    .lock()
                    .expect("js typert contributions poisoned")
                    .remove(registration_id);
                Ok(Some(Value::Null))
            }
            _ => Ok(None),
        }
    }

    fn persistence_service(&self) -> Result<Arc<SessionPersistenceService>, String> {
        let services = self
            .services
            .lock()
            .expect("js host services slot poisoned")
            .clone()
            .ok_or_else(|| "host service view is unavailable".to_owned())?;
        services
            .get_str::<SessionPersistenceService>("sessionPersistence")
            .ok_or_else(|| "sessionPersistence service is unavailable".to_owned())
    }

    fn admit_persistence_handle(
        &self,
        handle: Box<dyn SessionHandle>,
    ) -> Result<dsh_prelude::serde_json::Value, String> {
        let descriptor = dsh_prelude::serde_json::json!({
            "id": handle.id().to_string(),
            "header": handle.header(),
            "inheritedEventCount": u64::from(handle.inherited_event_count()),
            "access": handle.access(),
        });
        let handle_id = uuid::Uuid::new_v4().to_string();
        let mut handles = self
            .persistence_handles
            .lock()
            .expect("js persistence handles poisoned");
        if handles.len() >= MAX_PERSISTENCE_HANDLES {
            return Err("session persistence handle capacity exhausted".to_owned());
        }
        handles.insert(handle_id.clone(), Arc::new(tokio::sync::Mutex::new(handle)));
        let mut descriptor = descriptor;
        descriptor["handleId"] = dsh_prelude::serde_json::Value::String(handle_id);
        Ok(descriptor)
    }

    async fn call_persistence(
        &self,
        method: &str,
        params: dsh_prelude::serde_json::Value,
    ) -> Result<Option<dsh_prelude::serde_json::Value>, String> {
        use dsh_prelude::serde_json::Value;
        let persistence = self.persistence_service()?;
        match method {
            "list" => {
                let snapshots = persistence
                    .list()
                    .await
                    .map_err(|error| error.to_string())?;
                Ok(Some(
                    dsh_prelude::serde_json::to_value(snapshots)
                        .map_err(|error| error.to_string())?,
                ))
            }
            "stat" => {
                let id = param_str(&params, "id")
                    .ok_or_else(|| "sessionPersistence stat requires a session id".to_owned())?;
                let snapshot = persistence
                    .stat(&SessionId::from(id.to_owned()))
                    .await
                    .map_err(|error| error.to_string())?;
                Ok(Some(match snapshot {
                    Some(snapshot) => dsh_prelude::serde_json::to_value(snapshot)
                        .map_err(|error| error.to_string())?,
                    None => Value::Null,
                }))
            }
            "flush" => {
                persistence
                    .flush()
                    .await
                    .map_err(|error| error.to_string())?;
                Ok(Some(Value::Null))
            }
            "open" => {
                let id = param_str(&params, "id")
                    .ok_or_else(|| "sessionPersistence open requires a session id".to_owned())?;
                let access = match param_str(&params, "access").unwrap_or("read") {
                    "read" => SessionAccess::Read,
                    "write" => SessionAccess::Write,
                    other => {
                        return Err(format!(
                            "sessionPersistence open access must be read or write, got {other}"
                        ));
                    }
                };
                let handle = persistence
                    .open(&SessionId::from(id.to_owned()), access)
                    .await
                    .map_err(|error| error.to_string())?;
                Ok(Some(self.admit_persistence_handle(handle)?))
            }
            "create" => {
                let header_value = params
                    .get("header")
                    .cloned()
                    .ok_or_else(|| "sessionPersistence create requires a header".to_owned())?;
                let header: SessionHeader = dsh_prelude::serde_json::from_value(header_value)
                    .map_err(|error| format!("invalid session header projection: {error}"))?;
                let mut options = SessionPersistenceCreateOptions::default();
                if let Some(count) = params.get("inheritedEventCount").and_then(Value::as_u64) {
                    options.inherited_event_count = Some(
                        dsh_core::ids::SessionLogOffset::try_from(count)
                            .map_err(|error| error.to_owned())?,
                    );
                }
                if let Some(parent) = params.get("parentSource").filter(|v| v.is_object()) {
                    let parent_id = parent
                        .get("sessionId")
                        .and_then(Value::as_str)
                        .ok_or_else(|| "fork source requires a session id".to_owned())?;
                    let end_seq = parent
                        .get("endSeq")
                        .and_then(Value::as_u64)
                        .ok_or_else(|| "fork source requires an end seq".to_owned())?;
                    let events: Vec<EventEnvelope> = dsh_prelude::serde_json::from_value(
                        parent
                            .get("events")
                            .cloned()
                            .unwrap_or(Value::Array(vec![])),
                    )
                    .map_err(|error| format!("invalid fork event projection: {error}"))?;
                    options.parent_source = Some(ParentForkSource {
                        session_id: SessionId::from(parent_id.to_owned()),
                        end_seq: dsh_core::ids::SessionLogOffset::try_from(end_seq)
                            .map_err(|error| error.to_owned())?,
                        events,
                    });
                }
                let handle = persistence
                    .create(header, options)
                    .await
                    .map_err(|error| error.to_string())?;
                Ok(Some(self.admit_persistence_handle(handle)?))
            }
            "handle" => {
                let handle_id = param_str(&params, "handleId")
                    .ok_or_else(|| "persistence handle operation requires a handle id".to_owned())?
                    .to_owned();
                let op = param_str(&params, "op")
                    .ok_or_else(|| "persistence handle operation requires an op".to_owned())?;
                let handle = self
                    .persistence_handles
                    .lock()
                    .expect("js persistence handles poisoned")
                    .get(&handle_id)
                    .cloned();
                let Some(handle) = handle else {
                    // Oracle close is idempotent; every other operation on a
                    // closed handle rejects.
                    if op == "close" {
                        return Ok(Some(Value::Null));
                    }
                    return Err("session handle is closed".to_owned());
                };
                if op == "close" {
                    self.persistence_handles
                        .lock()
                        .expect("js persistence handles poisoned")
                        .remove(&handle_id);
                    handle
                        .lock()
                        .await
                        .close()
                        .await
                        .map_err(|error| error.to_string())?;
                    return Ok(Some(Value::Null));
                }
                // Per-handle async mutex serializes operations exactly like the
                // oracle's single-owner handle ordering, without holding the
                // registry lock across backend I/O.
                let guard = handle.lock().await;
                let result = match op {
                    "read" => {
                        let offset = params.get("offset").and_then(Value::as_u64).unwrap_or(0);
                        let length = params
                            .get("length")
                            .and_then(Value::as_u64)
                            .map(|value| value as usize);
                        guard
                            .read(offset, length)
                            .await
                            .map(|result| {
                                dsh_prelude::serde_json::json!({
                                    "eventState": result.event_state,
                                    "events": result.events,
                                })
                            })
                            .map_err(|error| error.to_string())
                    }
                    "append" => {
                        let events: Vec<EventEnvelope> = dsh_prelude::serde_json::from_value(
                            params
                                .get("events")
                                .cloned()
                                .unwrap_or(Value::Array(vec![])),
                        )
                        .map_err(|error| format!("invalid append event projection: {error}"))?;
                        guard
                            .append(&events)
                            .await
                            .map(|()| Value::Null)
                            .map_err(|error| error.to_string())
                    }
                    "flush" => guard
                        .flush()
                        .await
                        .map(|()| Value::Null)
                        .map_err(|error| error.to_string()),
                    other => Err(format!("unknown persistence handle op {other}")),
                }?;
                Ok(Some(result))
            }
            _ => Ok(None),
        }
    }

    async fn call_sessions(
        &self,
        method: &str,
        _params: dsh_prelude::serde_json::Value,
    ) -> Result<Option<dsh_prelude::serde_json::Value>, String> {
        let services = self
            .services
            .lock()
            .expect("js host services slot poisoned")
            .clone()
            .ok_or_else(|| "host service view is unavailable".to_owned())?;
        let sessions = services
            .get_str::<SessionStore>("sessions")
            .ok_or_else(|| "sessions service is unavailable".to_owned())?;
        match method {
            "snapshot" => Ok(Some(live_session_facts(&sessions))),
            _ => Ok(None),
        }
    }

    async fn call_gateway(
        &self,
        method: &str,
        params: dsh_prelude::serde_json::Value,
    ) -> Result<Option<dsh_prelude::serde_json::Value>, String> {
        use dsh_prelude::serde_json::{Value, json};
        let gateway = wait_for_service(&self.gateway)
            .await
            .ok_or_else(|| "typertGateway service is unavailable".to_owned())?;
        let peer = PeerScope::owner(Interactions::Answer);
        let signal = AbortSignal::new();
        match method {
            "invoke" => {
                let request = params
                    .get("request")
                    .ok_or_else(|| "gateway invoke requires a request".to_owned())?;
                let namespace = request
                    .get("namespace")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "gateway invoke requires a namespace".to_owned())?
                    .to_owned();
                let method_name = request
                    .get("method")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "gateway invoke requires a method".to_owned())?
                    .to_owned();
                let args = request
                    .get("args")
                    .and_then(Value::as_object)
                    .cloned()
                    .ok_or_else(|| "gateway invoke requires object arguments".to_owned())?;
                let invocation = InvokeRemoteRequest {
                    namespace,
                    method: method_name,
                    args,
                    peer,
                    signal,
                    uplink: None,
                    uplink_window: None,
                };
                match gateway.invoke(invocation).await {
                    Ok(RemoteReply::Value(value)) => Ok(Some(value.unwrap_or(Value::Null))),
                    Ok(RemoteReply::Stream(_)) => Err(
                        "gateway invocation returned a stream through the unary projection"
                            .to_owned(),
                    ),
                    Err(error) => Err(error.to_string()),
                }
            }
            "dispatchRpc" => {
                let endpoint = param_str(&params, "endpoint")
                    .ok_or_else(|| "gateway dispatch requires an endpoint".to_owned())?;
                let payload = params.get("payload").cloned().unwrap_or(Value::Null);
                let result = match parse_remote_call(endpoint, &payload, &peer) {
                    Err(error) => json!({ "ok": false, "error": error.to_failure().to_value() }),
                    Ok(call) => {
                        let invocation = InvokeRemoteRequest {
                            namespace: call.namespace,
                            method: call.method,
                            args: call.args,
                            peer,
                            signal,
                            uplink: None,
                            uplink_window: None,
                        };
                        match gateway.invoke(invocation).await {
                            Ok(RemoteReply::Value(value)) => match value {
                                Some(value) => json!({ "ok": true, "value": value }),
                                None => json!({ "ok": true }),
                            },
                            Ok(RemoteReply::Stream(_)) => {
                                let error = RemoteError::gateway(
                                    GatewayErrorCode::InvocationUnavailable,
                                    endpoint,
                                    "stream Remote method requires the stream carrier",
                                    None,
                                );
                                json!({ "ok": false, "error": error.to_failure().to_value() })
                            }
                            Err(error) => {
                                json!({ "ok": false, "error": error.to_failure().to_value() })
                            }
                        }
                    }
                };
                Ok(Some(result))
            }
            _ => Ok(None),
        }
    }
}

#[dsh_prelude::async_trait]
impl JsHostServiceHandler for JsRuntimeHostServiceHandler {
    async fn call(
        &self,
        service: &str,
        params: dsh_prelude::serde_json::Value,
    ) -> Result<Option<dsh_prelude::serde_json::Value>, String> {
        if let Some(method) = service.strip_prefix("settings/") {
            return self.call_settings(method, params).await;
        }
        if let Some(method) = service.strip_prefix("subprocess/") {
            return self.call_subprocess(method, params).await;
        }
        if let Some(method) = service.strip_prefix("typert/") {
            return self.call_typert(method, params).await;
        }
        if let Some(method) = service.strip_prefix("typertGateway/") {
            return self.call_gateway(method, params).await;
        }
        if let Some(method) = service.strip_prefix("sessionPersistence/") {
            return self.call_persistence(method, params).await;
        }
        if let Some(method) = service.strip_prefix("sessions/") {
            return self.call_sessions(method, params).await;
        }
        tracing::debug!(service, "js host service call reached composite dispatch");
        let agent_plane = self
            .agent_plane
            .lock()
            .expect("js agent plane poisoned")
            .clone();
        if let Some(agent_plane) = agent_plane {
            return agent_plane.call(service, params).await;
        }
        tracing::debug!(service, "js host service call unmatched");
        Ok(None)
    }
}

/// Install the host-service bridge owner and mirror maintenance. Worker
/// projections pull one hydration snapshot per activation scope and receive a
/// full replacement snapshot on every canonical registry mutation; settings
/// and gateway calls are answered by the same composite owner so one bridge
/// slot never overwrites another.
fn install_host_service_bridge(
    node_bridge: &Arc<NodeJsBridge>,
    agent_plane: Arc<Mutex<Option<JsAgentPlaneServiceHandler>>>,
    settings: Arc<Mutex<Option<Arc<SettingsForms>>>>,
    gateway: Arc<Mutex<Option<Arc<TypertGateway>>>>,
    services: Arc<Mutex<Option<WeakServices>>>,
) {
    node_bridge.set_host_service_handler(Some(Arc::new(JsRuntimeHostServiceHandler {
        agent_plane,
        settings,
        gateway,
        bridge: node_bridge.clone(),
        services,
        persistence_handles: Mutex::new(HashMap::new()),
        presentations: Mutex::new(HashMap::new()),
        typert_contributions: Mutex::new(HashMap::new()),
        subprocesses: Mutex::new(HashMap::new()),
    })));
}

/// Boot-time provider that captures the root service view for the worker
/// host-service bridge and wires live Session store mirror pushes. Mounted
/// before activation so worker calls issued DURING activation resolve against
/// the same service map the loader's own injection ordering observes.
struct RuntimeServicesCapture {
    slot: Arc<Mutex<Option<WeakServices>>>,
    bridge: Arc<NodeJsBridge>,
}

#[dsh_prelude::async_trait]
impl Plugin for RuntimeServicesCapture {
    fn name(&self) -> &'static str {
        "runtime-services-capture"
    }

    async fn apply(&self, ctx: &CordisContext) -> Result<()> {
        *self.slot.lock().expect("js host services slot poisoned") = Some(ctx.weak_services());
        // The event plane and the live session store activate after this
        // provider. Poll for both, then mirror the canonical store into the
        // worker: one initial snapshot plus one replacement push per creation
        // or disposal, exactly the agent-plane mirror cadence. Polling stops
        // at activation teardown; the boot-time composition always settles
        // both services within seconds.
        let weak = ctx.weak_services();
        let bridge = self.bridge.clone();
        let activation = ctx.clone();
        tokio::spawn(async move {
            for _ in 0..1200 {
                let plane = weak.get_str::<EventPlane>(EVENT_PLANE_SERVICE_KEY);
                let sessions = weak.get_str::<SessionStore>("sessions");
                if let (Some(plane), Some(sessions)) = (plane, sessions) {
                    let push = {
                        let bridge = bridge.clone();
                        let sessions = sessions.clone();
                        move || {
                            let facts = live_session_facts(&sessions);
                            let bridge = bridge.clone();
                            tokio::spawn(async move {
                                bridge.push_event("sessions/snapshot", facts).await;
                            });
                        }
                    };
                    push();
                    let plane = plane.clone();
                    for event in ["session/created", "session/disposed"] {
                        let push = push.clone();
                        if let Err(error) = plane.event::<LiveSession>(event).on(
                            &activation,
                            false,
                            move |_session: &LiveSession| {
                                push();
                                Ok(())
                            },
                        ) {
                            tracing::warn!(event, error = %error, "session mirror listener registration failed");
                        }
                    }
                    return;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            tracing::warn!(
                "session mirror wiring timed out: event plane or session store never appeared"
            );
        });
        Ok(())
    }
}

fn install_agent_plane_mirror(
    node_bridge: &Arc<NodeJsBridge>,
    agents: LiveAgentRegistry,
    subagents: Arc<NativeSubagentService>,
    credentials: Arc<HarnessCredentialService>,
) {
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

    #[test]
    fn package_entrypoint_uses_exact_runtime_exports() {
        let root =
            std::env::temp_dir().join(format!("dsh-runtime-boot-test-{}", uuid::Uuid::new_v4()));
        let package = root.join("package");
        std::fs::create_dir_all(package.join("lib")).unwrap();
        std::fs::write(
            package.join("package.json"),
            r#"{
              "name":"@deepseek-ai/fixture",
              "exports":{
                ".":{"types":"./lib/index.d.ts","default":"./lib/index.js"},
                "./host":"./lib/host.js"
              }
            }"#,
        )
        .unwrap();
        std::fs::write(package.join("lib/index.js"), "").unwrap();
        std::fs::write(package.join("lib/host.js"), "").unwrap();
        assert_eq!(
            package_entrypoint(&package, "@deepseek-ai/fixture", "@deepseek-ai/fixture").unwrap(),
            package.join("lib/index.js")
        );
        assert_eq!(
            package_entrypoint(
                &package,
                "@deepseek-ai/fixture",
                "@deepseek-ai/fixture/host"
            )
            .unwrap(),
            package.join("lib/host.js")
        );
        assert!(
            package_entrypoint(
                &package,
                "@deepseek-ai/fixture",
                "@deepseek-ai/fixture/missing"
            )
            .is_err()
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn package_roots_are_scoped_and_reject_traversal() {
        assert_eq!(
            valid_package_root("@deepseek-ai/dsh-tool-cordis/host"),
            Some("@deepseek-ai/dsh-tool-cordis".to_owned())
        );
        assert_eq!(
            valid_package_root("plain/subpath"),
            Some("plain".to_owned())
        );
        assert!(valid_package_root("../escape").is_none());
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
