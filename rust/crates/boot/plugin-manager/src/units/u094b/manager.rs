//! Native profile plugin manager facade.
//!
//! This type owns the same profile files and pnpm operations as the TypeScript
//! manager. Live Cordis loader inventory, HMR application, approval UI, remote
//! events, and the Official bundle catalog are injected integration seams rather
//! than hidden global state; their absence is represented honestly as restart-
//! required/static inventory behavior.

use crate::units::u094a::{approve_builds, record_pending_builds};
use crate::units::u094b::install_failure::{InstallFailureFacts, classify_install_failure};
use crate::units::u094b::install_spec::{
    ParsedInstallSpec, dependency_spec, parse_install_spec, ssh_git_spec,
};
use crate::units::u094b::official_install_target::official_bundle_install_target;
use crate::units::u094b::update_record::{self, UpdateRecord};
use crate::units::u094c::operations::{
    OperationCancellation, PackageOperationContext, PackageOperationOptions, PackageViewOptions,
    anchor_path_spec, direct_dependencies, read_profile_registry, registry_arguments,
    parent_environment, run_locked_plugin_command, run_plugin_command, run_profile_pnpm,
    view_profile_package,
};
use crate::units::u094c::patch::{PluginPatchContext, bundle_patch_rows, write_plugin_enabled};
use crate::units::u094c::registry::{
    RegistryFailureAttribution, attribute_failure, normalize_registry, registry_plan,
};
use crate::units::u094c::types::*;
use crate::units::u094c::versions::{
    VERSION_FIELDS, VERSION_LIST_FIELDS, newer_versions, version_facts,
};
use dsh_boot_app_boot::units::u093a::{
    PATCH_FILENAME, PROFILE_COMPATIBILITY_FILENAME, assert_bundle_platform, bundle_patch_paths,
    compose_entries, evaluate_plugin_compatibility, load_optional_patches, load_overlay_patches,
    read_profile_compatibility, read_profile_manifest, read_profile_version_exemptions,
    resolve_bundle_dir, set_profile_version_exemption, write_profile_bundles,
};
use dsh_boot_app_boot::units::u093d::{PluginPackages, PluginPackagesConfig};
use dsh_cordis::events::{EVENT_PLANE_SERVICE_KEY, EventPlane};
use dsh_cordis::js_bridge::JsServiceValue;
use dsh_cordis::{Context as CordisContext, Plugin};
use dsh_host_plugin_inventory::tier_index::Part;
use dsh_prelude::async_trait;
use dsh_prelude::tokio::sync::watch;
use dsh_util_atomic_write::{
    FileLockOptions, WriteFileAtomicOptions, with_file_lock, write_file_atomic,
};
use dsh_util_plugin_detail::units::u072b::{
    DetailFailure, DetailImageResponse, DocumentOrigin, language_chain,
    read_package_document_local, read_package_image_local,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub const NPMMIRROR_REGISTRY: &str = "https://registry.npmmirror.com";

/// Static metadata for an Official catalog entry, injected by the application
/// because the catalog itself belongs to the official-bundles package.
#[derive(Debug, Clone, PartialEq)]
pub struct OfficialCatalogEntry {
    pub package_name: String,
    pub meta: Option<PluginLocalizedMeta>,
    pub platforms: Option<Value>,
}

/// Immutable manager configuration with the TypeScript defaults already applied.
#[derive(Debug, Clone)]
pub struct PluginManagerConfig {
    pub profile: String,
    pub profile_dir: PathBuf,
    pub install_anchor: PathBuf,
    pub cwd: PathBuf,
    pub home: Option<PathBuf>,
    pub pnpm_command: String,
    pub output_bytes: usize,
    pub lock_wait_ms: u64,
    pub inspect_timeout_ms: u64,
    pub idle_timeout_ms: u64,
    /// Maximum duration of each HTTP(S) and SSH access probe of a self-hosted
    /// Git repository before installation, in milliseconds.
    pub git_transport_timeout_ms: u64,
    pub fallback_registries: Vec<String>,
    pub registry: RegistryValue,
    pub version_list_limit: usize,
    pub runtime_version: String,
    /// Whether the host HMR service is present. Without it every successful
    /// persistent change is restart-required, matching startup-only profiles.
    pub hmr: bool,
    /// Bundle layers that were running when this process started. Startup-only
    /// removal keeps their package payload available until restart.
    pub started_bundles: Vec<String>,
    pub optional_bundles: BTreeSet<String>,
    pub protected_plugins: BTreeSet<String>,
    pub official_catalog: Vec<OfficialCatalogEntry>,
}

impl PluginManagerConfig {
    pub fn new(profile: impl Into<String>, profile_dir: PathBuf, install_anchor: PathBuf) -> Self {
        Self {
            profile: profile.into(),
            profile_dir,
            install_anchor,
            cwd: std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
            home: None,
            pnpm_command: "pnpm".into(),
            output_bytes: 16_384,
            lock_wait_ms: 120_000,
            inspect_timeout_ms: 20_000,
            idle_timeout_ms: 600_000,
            git_transport_timeout_ms: 5_000,
            fallback_registries: vec![NPMMIRROR_REGISTRY.into()],
            registry: None,
            version_list_limit: 20,
            runtime_version: dsh_boot_app_boot::units::u093a::dsh_runtime_version(),
            hmr: false,
            started_bundles: Vec::new(),
            optional_bundles: BTreeSet::new(),
            protected_plugins: BTreeSet::new(),
            official_catalog: Vec::new(),
        }
    }
}

struct InstallControl {
    cancellation: OperationCancellation,
    applying: bool,
    result: watch::Sender<Option<ChangeResult>>,
}

struct ActiveInstall<'a> {
    installs: &'a Mutex<HashMap<PluginInstallRequestId, InstallControl>>,
    id: &'a str,
    result: watch::Sender<Option<ChangeResult>>,
}

impl ActiveInstall<'_> {
    fn begin_applying(&self) -> bool {
        if let Ok(mut installs) = self.installs.lock()
            && let Some(control) = installs.get_mut(self.id)
            && control.result.same_channel(&self.result)
            && !control.cancellation.is_cancelled()
        {
            control.applying = true;
            return true;
        }
        false
    }
}

impl Drop for ActiveInstall<'_> {
    fn drop(&mut self) {
        if let Ok(mut installs) = self.installs.lock()
            && installs.get(self.id).is_some_and(|control| control.result.same_channel(&self.result))
        {
            installs.remove(self.id);
        }
    }
}

/// The profile manifest's `dependencies` field in document order. Oracle
/// `readBundles` reads only this field — not dev or optional sections — and
/// the name union preserves its key order.
fn ordered_dependencies(profile_dir: &Path) -> Result<Vec<(String, String)>, String> {
    let text = fs::read_to_string(profile_dir.join("package.json")).map_err(|e| e.to_string())?;
    let value: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    Ok(value
        .get("dependencies")
        .and_then(Value::as_object)
        .map(|deps| {
            deps.iter()
                .filter_map(|(name, spec)| {
                    spec.as_str().map(|spec| (name.clone(), spec.to_owned()))
                })
                .collect()
        })
        .unwrap_or_default())
}

fn installation_dependency_names(anchor: &Path) -> Result<Vec<String>, String> {
    let installation: Value =
        serde_json::from_str(&fs::read_to_string(anchor).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    Ok(installation
        .get("dependencies")
        .and_then(Value::as_object)
        .map(|deps| deps.keys().cloned().collect())
        .unwrap_or_default())
}

/// The name and folder of the package that `file` belongs to, for one in a
/// folder of its own inside the bundle at `bundle`.
fn package_inside(bundle: &Path, file: &Path) -> Option<(String, PathBuf)> {
    let file = fs::canonicalize(file).ok()?;
    let dir = file
        .ancestors()
        .skip(1)
        .take_while(|dir| *dir != bundle && dir.starts_with(bundle))
        .find(|dir| dir.join("package.json").is_file())?;
    let manifest: Value = serde_json::from_slice(&fs::read(dir.join("package.json")).ok()?).ok()?;
    Some((manifest.get("name")?.as_str()?.to_owned(), dir.to_path_buf()))
}

fn leaf_rows(rows: &[Value]) -> Vec<Value> {
    let mut out = Vec::new();
    fn visit(row: &Value, out: &mut Vec<Value>) {
        out.push(row.clone());
        if row.get("group").and_then(Value::as_bool) == Some(true) {
            if let Some(children) = row.get("config").and_then(Value::as_array) {
                for child in children {
                    visit(child, out);
                }
            }
        }
    }
    for row in rows {
        visit(row, &mut out);
    }
    out
}

/// How long the end of the manager waits for stopped package runs.
const STOP_WAIT: std::time::Duration = std::time::Duration::from_secs(5);

/// The profile files an installation writes and a failed or cancelled one restores.
const RESTORED_FILES: [&str; 2] = ["package.json", "pnpm-lock.yaml"];

/// The profile files an installation may rewrite, as they are now; absent files read as `None`.
fn read_restored_files(profile_dir: &Path) -> Result<Vec<(PathBuf, Option<String>)>, String> {
    let mut files = Vec::new();
    for name in RESTORED_FILES {
        let path = profile_dir.join(name);
        match fs::read_to_string(&path) {
            Ok(text) => files.push((path, Some(text))),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => files.push((path, None)),
            Err(error) => return Err(error.to_string()),
        }
    }
    Ok(files)
}

/// Put the profile files back; pnpm has exited by the time this runs.
pub(super) async fn restore_profile_files(files: &[(PathBuf, Option<String>)]) -> Result<(), String> {
    for (path, content) in files {
        match content {
            Some(content) => {
                write_file_atomic(
                    path.clone(),
                    content.clone(),
                    WriteFileAtomicOptions {
                        mode: 0o600,
                        dir_mode: None,
                    },
                )
                .await
                .map_err(|error| error.to_string())?;
            }
            None => {
                if let Err(error) = fs::remove_file(path)
                    && error.kind() != std::io::ErrorKind::NotFound
                {
                    return Err(format!("{}: {error}", path.display()));
                }
            }
        }
    }
    Ok(())
}

/// The package name a local directory declares, or `None` without a readable manifest.
fn package_name_at_path(dir: &Path) -> Option<String> {
    let text = fs::read_to_string(dir.join("package.json")).ok()?;
    let value: Value = serde_json::from_str(&text).ok()?;
    value.get("name").and_then(Value::as_str).map(str::to_owned)
}

/// The package an installation spec names before pnpm runs: a registry name, a
/// local directory's manifest name, or the dependency saved with this git or
/// tarball spec or the SSH form of its Git URL, compared as the plugin list
/// shows saved specs. Oracle `specPackageName`.
fn spec_package_name(
    spec: &str,
    dependencies: &[(String, String)],
    profile_dir: &Path,
) -> Option<String> {
    let parsed = parse_install_spec(spec).unwrap_or(ParsedInstallSpec::Registry {
        spec: spec.into(),
        name: spec.into(),
        range: None,
    });
    match parsed {
        ParsedInstallSpec::Registry { name, .. } => Some(name),
        ParsedInstallSpec::Path { path, .. } => package_name_at_path(Path::new(&path)),
        ref parsed => {
            let alternative = match parsed {
                ParsedInstallSpec::Tarball {
                    path: Some(path), ..
                } => Some(format!("file:{path}")),
                _ => ssh_git_spec(parsed),
            };
            let specs: Vec<String> = match alternative {
                Some(alternative) => vec![spec.to_owned(), alternative],
                None => vec![spec.to_owned()],
            };
            dependencies
                .iter()
                .find(|(dependency, saved)| {
                    specs.iter().any(|candidate| {
                        candidate == &dependency_spec(dependency, saved, profile_dir, None)
                    })
                })
                .map(|(dependency, _)| dependency.clone())
        }
    }
}

/// The environment of a Git check: it never prompts.
fn git_environment() -> BTreeMap<String, String> {
    let mut environment = parent_environment();
    for (key, value) in [
        ("LC_ALL", "C"),
        ("GIT_TERMINAL_PROMPT", "0"),
        ("GCM_INTERACTIVE", "never"),
        ("GIT_ASKPASS", ""),
        ("SSH_ASKPASS", ""),
        ("SSH_ASKPASS_REQUIRE", "never"),
    ] {
        environment.insert(key.to_owned(), value.to_owned());
    }
    environment
}

/// Probe whether Git can read a repository with the installer's Git
/// configuration and credential helpers, prompting never being possible.
/// Oracle `readable` in git-transport.ts: timeouts and cancellation fail closed.
async fn probe_git_readable(
    repository: &str,
    dir: &Path,
    timeout_ms: u64,
    cancellation: &OperationCancellation,
) -> bool {
    let environment = git_environment();
    let mut process = dsh_prelude::tokio::process::Command::new("git");
    process
        .args([
            "-c",
            "core.askPass=",
            "ls-remote",
            "--exit-code",
            "--",
            repository,
            "HEAD",
        ])
        .current_dir(dir)
        .env_clear()
        .envs(&environment)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true);
    let mut child = match process.spawn() {
        Ok(child) => child,
        Err(_) => return false,
    };
    let cancelled = cancellation.cancelled();
    let wait = child.wait();
    dsh_prelude::tokio::pin!(wait);
    dsh_prelude::tokio::pin!(cancelled);
    dsh_prelude::tokio::select! {
        status = &mut wait => status.map(|status| status.success()).unwrap_or(false),
        _ = dsh_prelude::tokio::time::sleep(std::time::Duration::from_millis(timeout_ms)) => false,
        _ = &mut cancelled => false,
    }
}

/// What the attempts and validation of one installation established: the
/// package the run installed, at its version, from the registry that answered.
struct InstallValidation {
    name: String,
    version: Option<String>,
    package: PackageResult,
    registries: Vec<RegistryValue>,
}

/// Read-only Git repository access probe seam. The production implementation
/// is `git ls-remote`; tests and embedders supply the exact answer they own,
/// as the oracle's module mocks do.
#[async_trait]
pub trait GitTransportProbe: Send + Sync {
    async fn readable(&self, repository: &str) -> bool;

    /// What Git said when it could not reach the repository's host at all.
    async fn unreachable(&self, _repository: &str) -> Option<String> {
        None
    }
}

/// Native profile plugin manager.
pub struct PluginManager {
    config: PluginManagerConfig,
    events: Arc<dyn PluginManagerEventSink>,
    installs: Arc<Mutex<HashMap<PluginInstallRequestId, InstallControl>>>,
    installed_from: Arc<Mutex<HashMap<String, RegistryValue>>>,
    inventory: Arc<Mutex<Vec<PluginInfo>>>,
    inventory_facade: Option<Arc<dyn PluginInventoryFacade>>,
    hmr: Option<Arc<dyn PluginHmrFacade>>,
    git_probe: Option<Arc<dyn GitTransportProbe>>,
    /// Cancelled when the manager ends; every package run ends with it.
    lifetime: OperationCancellation,
}

/// The validator returns strings for both invalid and unsupported declarations.
/// Validate against a declared platform to distinguish them without parsing prose.
fn platform_error(declaration: Option<&Value>) -> Option<ManagementError> {
    let declaration = declaration?;
    let host = crate::units::u094c::run_tree::node_platform();
    let diagnostic = assert_bundle_platform(Some(declaration), host).err()?;
    let first = declaration.get(0).and_then(Value::as_str);
    if !first.is_some_and(|name| assert_bundle_platform(Some(declaration), name).is_ok()) {
        return Some(ManagementError::operation(diagnostic));
    }
    let mut error = ManagementError::new(ManagementErrorCode::UnsupportedPlatform);
    error.platforms = declaration.as_array().map(|list| {
        list.iter().filter_map(Value::as_str).map(str::to_owned).collect()
    });
    Some(error)
}

impl PluginManager {
    pub fn new(config: PluginManagerConfig) -> Self {
        Self {
            config,
            events: Arc::new(NullPluginManagerEvents),
            installs: Arc::new(Mutex::new(HashMap::new())),
            installed_from: Arc::new(Mutex::new(HashMap::new())),
            lifetime: OperationCancellation::default(),
            inventory: Arc::new(Mutex::new(Vec::new())),
            inventory_facade: None,
            hmr: None,
            git_probe: None,
        }
    }

    pub fn config(&self) -> &PluginManagerConfig {
        &self.config
    }

    /// Install the event sink before the service is published. Construction-time
    /// injection keeps event publication free of a hidden global owner.
    pub fn with_events(mut self, events: Arc<dyn PluginManagerEventSink>) -> Self {
        self.events = events;
        self
    }

    /// Read inventory through the host facade on every list call. The fallback
    /// snapshot remains for embedders that genuinely cannot supply live Loader state.
    pub fn with_inventory_facade(mut self, inventory: Arc<dyn PluginInventoryFacade>) -> Self {
        self.inventory_facade = Some(inventory);
        self
    }

    /// Connect the lifecycle owner used after persistent composition changes.
    pub fn with_hmr(mut self, hmr: Arc<dyn PluginHmrFacade>) -> Self {
        self.hmr = Some(hmr);
        self
    }

    /// Replace the Git access probe used to choose a self-hosted repository's
    /// transport before installation. Production uses `git ls-remote`.
    pub fn with_git_transport_probe(mut self, probe: Arc<dyn GitTransportProbe>) -> Self {
        self.git_probe = Some(probe);
        self
    }

    /// Probe one repository through the injected seam or the real Git child.
    async fn git_readable(&self, repository: &str, cancellation: &OperationCancellation) -> bool {
        if let Some(probe) = &self.git_probe {
            return probe.readable(repository).await;
        }
        probe_git_readable(
            repository,
            &self.config.profile_dir,
            self.config.git_transport_timeout_ms,
            cancellation,
        )
        .await
    }

    /// The failed check of a Git repository whose host cannot be reached. One
    /// that needs credentials is reachable. Oracle `gitHostUnreachable`.
    async fn git_host_unreachable(&self, spec: &str) -> Option<PackageResult> {
        let Ok(ParsedInstallSpec::Git { spec, host }) = parse_install_spec(spec) else {
            return None;
        };
        let address = spec.split('#').next().unwrap_or_default();
        let repository = ["github:", "gitlab:", "bitbucket:", "gist:"]
            .iter()
            .find_map(|prefix| {
                let (head, path) = address.split_at_checked(prefix.len())?;
                head.eq_ignore_ascii_case(prefix).then(|| format!("https://{host}/{path}"))
            })
            .unwrap_or_else(|| address.strip_prefix("git+").unwrap_or(address).to_owned());
        let dir = &self.config.profile_dir;
        let (output, timed_out, exit_code) = if let Some(probe) = &self.git_probe {
            (probe.unreachable(&repository).await?, false, 128)
        } else {
            let mut process = dsh_prelude::tokio::process::Command::new("git");
            process
                .args(["-c", "credential.helper=", "ls-remote", "--", &repository, "HEAD"])
                .current_dir(dir)
                .env_clear()
                .envs(git_environment())
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::piped())
                .kill_on_drop(true);
            let limit = self.config.git_transport_timeout_ms;
            let _running = self.lifetime.begin();
            let run = process.spawn().ok()?.wait_with_output();
            let run = dsh_prelude::tokio::time::timeout(std::time::Duration::from_millis(limit), run);
            let answer = dsh_prelude::tokio::select! {
                answer = run => answer,
                _ = self.lifetime.cancelled() => return None,
            };
            match answer {
                Ok(Ok(answer)) if answer.status.success() => return None,
                Ok(Ok(answer)) => (
                    String::from_utf8_lossy(&answer.stderr).into_owned(),
                    false,
                    answer.status.code().unwrap_or(1),
                ),
                Ok(Err(_)) => return None,
                Err(_) => (format!("dsh: connection to {host} timed out after {limit}ms\n"), true, 1),
            }
        };
        let kind = classify_install_failure(&InstallFailureFacts {
            log: output.clone(),
            spawn_enoent: false,
            timed_out,
        });
        if !matches!(kind, PluginInstallFailureKind::Network | PluginInstallFailureKind::Timeout) {
            return None;
        }
        let logs = dir.join(".plugin-manager").join("logs");
        let log = logs.join(format!("github-connection-{}", dsh_prelude::uuid::Uuid::new_v4().simple())).join("git.log");
        if let Some(parent) = log.parent() {
            let _ = fs::create_dir_all(parent).and_then(|()| fs::write(&log, &output));
        }
        let mut result = PackageResult::new(exit_code, output, false, log.display().to_string());
        result.kind = Some(kind);
        result.timed_out = timed_out.then_some(true);
        Some(result)
    }

    /// Choose how pnpm clones an HTTP(S) Git repository that has an SSH form:
    /// probe the spec's URL, and when HTTP(S) cannot read it, probe the SSH
    /// form. Oracle `chooseGitTransport`.
    async fn choose_git_install_spec(
        &self,
        spec: &str,
        parsed: &ParsedInstallSpec,
        cancellation: &OperationCancellation,
    ) -> String {
        let Some(ssh) = ssh_git_spec(parsed) else {
            return spec.to_owned();
        };
        let strip = |value: &str| {
            let stripped = value
                .strip_prefix("git+")
                .unwrap_or(value)
                .split('#')
                .next()
                .unwrap_or("");
            stripped.to_owned()
        };
        if self.git_readable(&strip(spec), cancellation).await {
            return spec.to_owned();
        }
        if cancellation.is_cancelled() {
            return spec.to_owned();
        }
        if self.git_readable(&strip(&ssh), cancellation).await {
            return ssh;
        }
        spec.to_owned()
    }

    pub fn emit_event(&self, event: &'static str, payload: Value) {
        if event == PLUGIN_MANAGER_CHANGED_EVENT
            && let Some(facade) = &self.inventory_facade
        {
            facade.forget_metadata();
        }
        self.events.emit(event, payload);
    }

    /// Reclassify the profile's packages into its plugin tier index, as after
    /// every install, removal and enablement change.
    pub fn refresh_tier_index(
        &self,
    ) -> Result<dsh_host_plugin_inventory::tier_index::TierIndex, String> {
        let bundles = self.list_bundles()?;
        let enabled = |name: &str| {
            bundles
                .iter()
                .any(|bundle| bundle.name == name && bundle.enabled)
        };
        dsh_host_plugin_inventory::tier_index::refresh(&self.config.profile_dir, &enabled, &self.parts(&bundles))
            .map_err(|error| error.to_string())
    }

    /// The other packages the installed bundles name in their rows.
    fn parts(&self, bundles: &[BundleInfo]) -> Vec<Part> {
        let packages = PluginPackages::new(PluginPackagesConfig { resolution: None });
        let mut parts = Vec::new();
        for bundle in bundles.iter().filter(|bundle| bundle.installed) {
            let Ok(dir) =
                resolve_bundle_dir("dsh", &bundle.name, &self.config.install_anchor, &self.config.profile_dir)
            else {
                continue;
            };
            // The profile may hold a link: what a bundle brings is beside the real folder.
            let dir = fs::canonicalize(&dir).unwrap_or(dir);
            let Ok(parent) = url::Url::from_file_path(dir.join("package.json")) else { continue };
            for row in &bundle.rows {
                // A file of the bundle is named by its address by now.
                let file = url::Url::parse(&row.module_name).ok().filter(|url| url.scheme() == "file");
                let found = if let Some(file) = file {
                    file.to_file_path().ok().and_then(|file| package_inside(&dir, &file))
                } else {
                    packages
                        .package_of(&row.module_name, parent.as_str())
                        .ok()
                        .flatten()
                        .map(|package| (package.name, package.dir))
                };
                if let Some((name, dir)) = found.filter(|(name, _)| *name != bundle.name) {
                    parts.push(Part { name, dir, of: bundle.name.clone() });
                }
            }
        }
        parts
    }

    fn refresh_tier_index_after_change(&self) {
        if let Err(error) = self.refresh_tier_index() {
            eprintln!(
                "plugin tier index of {}: {error}",
                self.config.profile_dir.display()
            );
        }
    }

    fn emit_changed(&self, result: &ChangeResult, reason: PluginChangeReason) {
        if result.changed {
            self.refresh_tier_index_after_change();
            self.emit_event(
                PLUGIN_MANAGER_CHANGED_EVENT,
                serde_json::json!({"reason": reason}),
            );
        }
    }

    /// Install/update the live inventory snapshot supplied by the host plugin
    /// inventory integration. This is data input, not a mutable authority.
    pub fn set_inventory_snapshot(&self, entries: Vec<PluginInfo>) {
        if let Ok(mut inventory) = self.inventory.lock() {
            *inventory = entries;
        }
    }

    fn operation_context(&self) -> PackageOperationContext {
        PackageOperationContext {
            profile: self.config.profile.clone(),
            dir: Some(self.config.profile_dir.clone()),
            install_anchor: self.config.install_anchor.clone(),
            cwd: self.config.cwd.clone(),
            home: self.config.home.clone(),
        }
    }

    /// Run one pnpm command in the profile, streaming its output as
    /// `plugin-manager/install-log` chunks of one job, closed by a chunk that
    /// carries the exit code (`null` when cancelled or when the run failed to
    /// start).
    /// The profile whose packages this manager changes.
    pub fn profile_dir(&self) -> &Path {
        &self.config.profile_dir
    }

    /// Run one package command for a package that is not a DSH bundle. The
    /// profile's selected bundles stay as they are. The command stops when
    /// `cancelled` resolves.
    pub async fn change_package(
        &self,
        args: &[String],
        cancelled: impl Future<Output = ()> + Send,
    ) -> Result<bool, String> {
        let stop = self.lifetime.child();
        let mut options = self.operation_options();
        options.cancellation = Some(stop.clone());
        options.activate_new_bundles = Some(false);
        let run = self.run_logged(args, &mut options, None, false);
        tokio::pin!(run);
        let result = tokio::select! {
            result = &mut run => result,
            _ = cancelled => {
                stop.cancel();
                run.await
            }
        }?;
        Ok(result.exit_code == 0 && result.timed_out != Some(true) && !stop.is_cancelled())
    }

    /// `holds_lock` says whether the caller holds the profile's write lock.
    async fn run_logged(
        &self,
        args: &[String],
        options: &mut PackageOperationOptions,
        request_id: Option<&PluginInstallRequestId>,
        holds_lock: bool,
    ) -> Result<PackageResult, String> {
        static JOBS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let job = JOBS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let chunk = PluginInstallLogChunk {
            request_id: request_id.cloned(),
            job_id: format!("{}-{job}", std::process::id()),
            argv: std::iter::once("pnpm".to_owned())
                .chain(args.iter().cloned())
                .collect(),
            cwd: self.config.profile_dir.display().to_string(),
            stream: InstallLogStream::Stdout,
            text: String::new(),
            exit_code: None,
        };
        let events = self.events.clone();
        let template = chunk.clone();
        options.on_output = Some(Arc::new(move |text: &str, stream| {
            let chunk = PluginInstallLogChunk {
                stream,
                text: text.to_owned(),
                ..template.clone()
            };
            if let Ok(payload) = serde_json::to_value(&chunk) {
                events.emit(PLUGIN_MANAGER_INSTALL_LOG_EVENT, payload);
            }
        }));
        let context = self.operation_context();
        let mut result = if holds_lock {
            run_locked_plugin_command(&context, args, options).await
        } else {
            run_plugin_command(&context, args, options).await
        };
        if let Ok(package) = &mut result
            && (package.exit_code != 0 || package.timed_out == Some(true))
            && package.kind.is_none()
        {
            package.kind = Some(classify_install_failure(&InstallFailureFacts {
                log: package.output.clone(),
                spawn_enoent: false,
                timed_out: package.timed_out == Some(true),
            }));
        }
        options.on_output = None;
        let cancelled = options
            .cancellation
            .as_ref()
            .is_some_and(OperationCancellation::is_cancelled);
        let last = match &result {
            Ok(package) => PluginInstallLogChunk {
                exit_code: Some((!cancelled).then_some(package.exit_code)),
                ..chunk
            },
            Err(error) => PluginInstallLogChunk {
                stream: InstallLogStream::Stderr,
                text: error.clone(),
                exit_code: Some(None),
                ..chunk
            },
        };
        if let Ok(payload) = serde_json::to_value(&last) {
            self.emit_event(PLUGIN_MANAGER_INSTALL_LOG_EVENT, payload);
        }
        result
    }

    fn operation_options(&self) -> PackageOperationOptions {
        PackageOperationOptions {
            command: Some(self.config.pnpm_command.clone()),
            cancellation: Some(self.lifetime.clone()),
            output_bytes: self.config.output_bytes,
            lock_wait_ms: Some(self.config.lock_wait_ms),
            idle_timeout_ms: Some(self.config.idle_timeout_ms),
            lookup_timeout_ms: Some(self.config.inspect_timeout_ms),
            runtime_version: self.config.runtime_version.clone(),
            ..PackageOperationOptions::default()
        }
    }

    /// Persist one bundle selection change. The caller holds the profile write
    /// lock; validation is the same whether the gesture is direct enablement or
    /// the deselection phase of removal.
    fn persist_bundle_selection(&self, name: &str, enabled: bool) -> Result<bool, ManagementError> {
        let mut manifest = read_profile_manifest("dsh", &self.config.profile_dir)
            .map_err(ManagementError::operation)?;
        let mut bundles = manifest.bundles();
        let present = bundles.iter().position(|bundle| bundle == name);
        if enabled || present.is_none() {
            let package_dir = resolve_bundle_dir(
                "dsh",
                name,
                &self.config.install_anchor,
                &self.config.profile_dir,
            )
            .map_err(ManagementError::operation)?;
            let bundle_manifest =
                read_profile_manifest("dsh", &package_dir).map_err(ManagementError::operation)?;
            if bundle_manifest
                .bundle()
                .and_then(|bundle| bundle.get("patch"))
                .is_none()
            {
                return Err(ManagementError::new(ManagementErrorCode::NotBundle));
            }
        }
        let changed = match (enabled, present) {
            (true, Some(_)) | (false, None) => false,
            (true, None) => {
                bundles.push(name.to_owned());
                true
            }
            (false, Some(index)) => {
                bundles.remove(index);
                true
            }
        };
        if changed {
            manifest = manifest.with_bundles(&bundles);
            write_profile_bundles(&self.config.profile_dir, &manifest, &bundles)
                .map_err(ManagementError::operation)?;
        }
        Ok(changed)
    }

    /// The exact persistent inputs whose before/after comparison defines
    /// `ChangeResult.changed` in the oracle manager.
    fn disk_state(&self) -> Result<String, String> {
        let mut state = String::new();
        for file in [
            "package.json",
            PATCH_FILENAME,
            "pnpm-workspace.yaml",
            PROFILE_COMPATIBILITY_FILENAME,
        ] {
            match fs::read_to_string(self.config.profile_dir.join(file)) {
                Ok(text) => state.push_str(&text),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(error.to_string()),
            }
            state.push('\0');
        }
        Ok(state)
    }

    /// Whether any contributed row still has a live fiber. Inventory entry ids
    /// are Loader-owned and may carry include prefixes, while bundle patches
    /// address the raw row id; compare the final segment as the oracle's
    /// `entry.options.id` projection does.
    fn contributions_in_use(&self, rows: &[BundleRowInfo]) -> bool {
        let inventory = self.inventory_entries();
        rows.iter().any(|row| {
            inventory.iter().any(|entry| {
                entry.fiber_phase.is_some()
                    && entry.module_name == row.module_name
                    && (entry.entry_id == row.row_id
                        || entry.entry_id.rsplit(':').next() == Some(row.row_id.as_str()))
            })
        })
    }

    /// Complete one removal result with the oracle's disk-state changed bit.
    /// Event publication follows the same commit point as the result: no
    /// removal event is synthesized before the persistent operation settles.
    fn finish_remove_result(&self, before: String, mut result: ChangeResult) -> ChangeResult {
        result.changed = self
            .disk_state()
            .map(|after| after != before)
            .unwrap_or(false);
        if result.application != ChangeApplication::RestartRequired {
            result.restart_reason = None;
        }
        if result.changed {
            self.refresh_tier_index_after_change();
        }
        self.emit_event(
            PLUGIN_MANAGER_CHANGED_EVENT,
            serde_json::json!({"reason": PluginChangeReason::Remove}),
        );
        result
    }

    fn remove_failure(&self, before: String, name: &str, error: ManagementError) -> ChangeResult {
        let result = self.failed_result(ChangeStage::Remove, name, error);
        self.finish_remove_result(before, result)
    }

    fn success_result(
        &self,
        stage: ChangeStage,
        target: impl Into<String>,
        enabled: Option<bool>,
    ) -> ChangeResult {
        let mut result = ChangeResult::initial(stage, target, self.config.hmr);
        result.changed = true;
        result.enabled = enabled;
        result
    }

    fn failed_result(
        &self,
        stage: ChangeStage,
        target: impl Into<String>,
        error: ManagementError,
    ) -> ChangeResult {
        let mut result = ChangeResult::initial(stage, target, self.config.hmr);
        result.application = ChangeApplication::Failed;
        result.restart_reason = None;
        result.error = Some(error);
        result
    }

    /// Apply the saved composition through the lifecycle owner. Startup-only
    /// profiles still validate the saved composition and truthfully report
    /// `restart-required`; HMR-capable profiles reconcile before the result is
    /// called applied.
    async fn apply_reload(&self, result: &mut ChangeResult, required_ids: &[String]) {
        if let Some(hmr) = &self.hmr {
            match hmr.reconcile_profile(required_ids).await {
                Ok((warnings, restart)) => {
                    result.warnings = Some(warnings);
                    if let Some(reason) = restart {
                        result.application = ChangeApplication::RestartRequired;
                        result.restart_reason = Some(reason);
                    }
                }
                Err(error) => {
                    result.application = ChangeApplication::Failed;
                    result.restart_reason = None;
                    result.error = Some(ManagementError::operation(error));
                }
            }
        } else if let Err(error) = self.composed_profile_rows() {
            result.application = ChangeApplication::Failed;
            result.restart_reason = None;
            result.error = Some(ManagementError::operation(error));
        }
    }

    async fn locked<T, Fut>(&self, operation: impl FnOnce() -> Fut) -> Result<T, String>
    where
        Fut: std::future::Future<Output = Result<T, String>>,
    {
        with_file_lock(
            self.config.profile_dir.join("package.json"),
            || {
                // Every change under this lock ends what an earlier update left.
                update_record::discard(&self.config.profile_dir);
                operation()
            },
            FileLockOptions {
                wait_ms: Some(self.config.lock_wait_ms),
            },
        )
        .await
        .map_err(|error| error.to_string())
    }

    /// Read granted exact-version exemptions and non-fatal record warnings.
    pub fn list_version_exemptions(&self) -> Value {
        let compatibility = read_profile_compatibility(&self.config.profile_dir);
        serde_json::json!({
            "runtimeVersion": self.config.runtime_version,
            "exemptions": compatibility.exemptions,
            "warnings": compatibility.warnings,
        })
    }

    /// Grant or revoke one exact plugin/runtime exemption.
    pub(super) async fn apply_set_version_exemption(
        &self,
        package_version: &str,
        runtime_version: &str,
        enabled: bool,
        accept_risk: Option<bool>,
    ) -> Result<ChangeResult, String> {
        let this = self;
        self.locked(|| async {
            if let Err(error) = set_profile_version_exemption(
                &this.config.profile_dir,
                package_version,
                runtime_version,
                enabled,
                accept_risk.unwrap_or(false),
                &this.config.runtime_version,
            ) {
                return Ok(this.failed_result(
                    ChangeStage::Enable,
                    package_version,
                    ManagementError::operation(error),
                ));
            }
            let mut result =
                this.success_result(ChangeStage::Enable, package_version, Some(enabled));
            this.apply_reload(&mut result, &[]).await;
            Ok(result)
        })
        .await
    }

    fn selected_and_dependencies(&self) -> Result<(Vec<String>, BTreeMap<String, String>), String> {
        let manifest = read_profile_manifest("dsh", &self.config.profile_dir)?;
        Ok((manifest.bundles(), direct_dependencies(&manifest)))
    }

    fn profile_patch_context(&self) -> PluginPatchContext {
        PluginPatchContext {
            install_anchor: self.config.install_anchor.clone(),
            dir: self.config.profile_dir.clone(),
            patch_path: self.config.profile_dir.join(PATCH_FILENAME),
        }
    }

    fn composed_profile_rows(&self) -> Result<Vec<Value>, String> {
        let patches = load_optional_patches("dsh", &self.config.profile_dir.join(PATCH_FILENAME))?
            .unwrap_or_default();
        let mut rows: Vec<Value> = bundle_patch_rows(&self.profile_patch_context())?
            .into_iter()
            .flatten()
            .collect();
        rows.extend(patches);
        Ok(leaf_rows(&compose_entries(&[rows])))
    }

    /// Current Loader-projection rows before management patch addressing.
    /// The inventory facade owns freshness; this read keeps no second cache.
    /// Without a host inventory snapshot this returns the injected empty
    /// inventory rather than inventing live module state.
    pub fn inventory_entries(&self) -> Vec<PluginInfo> {
        if let Some(facade) = &self.inventory_facade {
            facade.plugin_inventory()
        } else {
            self.inventory
                .lock()
                .map(|rows| rows.clone())
                .unwrap_or_default()
        }
    }

    /// Read current plugins with oracle management patch addressing.
    pub fn list_plugins(&self) -> Result<Vec<PluginInfo>, String> {
        let rows = self.composed_profile_rows()?;
        let inventory = self.inventory_entries();
        Ok(inventory
            .into_iter()
            .map(|mut entry| {
                let runtime_id = entry
                    .entry_id
                    .rsplit(':')
                    .next()
                    .unwrap_or(entry.entry_id.as_str());
                let candidates: Vec<&Value> = rows
                    .iter()
                    .filter(|row| row.get("id").and_then(Value::as_str) == Some(runtime_id))
                    .collect();
                if self.config.protected_plugins.contains(&entry.module_name) {
                    entry.read_only_reason = Some(ReadOnlyReason::ManagementRequired);
                    entry.patch_id = None;
                } else if candidates.len() != 1
                    || candidates[0].get("name").and_then(Value::as_str)
                        != Some(entry.module_name.as_str())
                {
                    entry.read_only_reason = Some(ReadOnlyReason::Unaddressable);
                    entry.patch_id = None;
                } else {
                    entry.patch_id = candidates[0]
                        .get("id")
                        .and_then(Value::as_str)
                        .map(str::to_owned);
                    entry.read_only_reason = None;
                }
                entry
            })
            .collect())
    }

    /// Live Loader entry ids keyed by tree-local runtime id.
    fn live_entry_ids(&self) -> HashMap<String, PluginEntryId> {
        let ids = match &self.inventory_facade {
            Some(facade) => facade.entry_ids(),
            None => self.inventory_entries().into_iter().map(|entry| entry.entry_id).collect(),
        };
        ids.into_iter()
            .map(|id| (id.rsplit(':').next().unwrap_or(id.as_str()).to_owned(), id))
            .collect()
    }

    /// Oracle `declaredRows`: rows come only from insert operations with group
    /// containers flattened away, each carrying its live Loader entry id and
    /// package display metadata when resolvable; non-insert patch ids the rows
    /// do not declare are the bundle's overrides.
    fn declared_rows(
        &self,
        package_dir: &Path,
        manifest: &dsh_boot_app_boot::units::u093a::ProfileManifest,
        packages: &PluginPackages,
        live: &HashMap<String, PluginEntryId>,
    ) -> Result<(Vec<BundleRowInfo>, Vec<String>), String> {
        let Some(bundle) = manifest.bundle().cloned() else {
            return Ok((Vec::new(), Vec::new()));
        };
        let mut operations = Vec::new();
        for file in bundle_patch_paths(package_dir, &bundle)? {
            if let Some(rows) = load_optional_patches("dsh", &file)? {
                operations.extend(rows);
            }
        }
        let insert_ops: Vec<Value> = operations
            .iter()
            .filter(|op| op.get("insert").is_some())
            .cloned()
            .collect();
        let composed = leaf_rows(&compose_entries(&[insert_ops]));
        let base_url = url::Url::from_file_path(package_dir.join("package.json"))
            .map(|url| url.to_string())
            .unwrap_or_default();
        let mut rows = Vec::new();
        let mut declared = BTreeSet::new();
        for row in composed {
            // Group rows are containers without a plugin inventory entry; their
            // children carry the switches.
            if row.get("group").and_then(Value::as_bool) == Some(true) {
                continue;
            }
            let Some(id) = row.get("id").and_then(Value::as_str) else {
                continue;
            };
            let Some(module_name) = row.get("name").and_then(Value::as_str) else {
                continue;
            };
            declared.insert(id.to_owned());
            let entry_id = live.get(id).cloned();
            let meta = packages
                .meta_of(module_name, &base_url)
                .and_then(|meta| serde_json::to_value(meta).ok());
            rows.push(BundleRowInfo {
                row_id: id.to_owned(),
                module_name: module_name.to_owned(),
                meta,
                entry_id,
            });
        }
        let mut overrides = Vec::new();
        let mut seen = BTreeSet::new();
        for op in &operations {
            if op.get("insert").is_some() {
                continue;
            }
            let Some(id) = op.get("id").and_then(Value::as_str) else {
                continue;
            };
            if declared.contains(id) || !seen.insert(id.to_owned()) {
                continue;
            }
            overrides.push(id.to_owned());
        }
        Ok((rows, overrides))
    }

    fn bundle_row_ids(&self, name: &str) -> Vec<String> {
        let Ok(package_dir) = resolve_bundle_dir(
            "dsh",
            name,
            &self.config.install_anchor,
            &self.config.profile_dir,
        ) else {
            return Vec::new();
        };
        let Ok(manifest) = read_profile_manifest("dsh", &package_dir) else {
            return Vec::new();
        };
        // Oracle `bundleRows`: every patch operation participates and group
        // containers keep their ids, unlike the row display projection.
        let Some(bundle) = manifest.bundle().cloned() else {
            return Vec::new();
        };
        let mut overlays = Vec::new();
        let mut operations = Vec::new();
        for file in bundle_patch_paths(&package_dir, &bundle).unwrap_or_default() {
            if let Ok(Some(rows)) = load_optional_patches("dsh", &file) {
                operations.extend(rows);
            }
        }
        overlays.push(operations);
        leaf_rows(&compose_entries(&overlays))
            .into_iter()
            .filter_map(|row| row.get("id").and_then(Value::as_str).map(str::to_owned))
            .collect()
    }

    /// Read installed, installation-provided, and injected Official catalog bundles.
    ///
    /// Oracle `readBundles` semantics: the name union keeps document order —
    /// selected bundles, then the profile manifest's `dependencies`, then the
    /// installation's, then the catalog — and a non-bundle package is listed
    /// only while it is selected or catalog-offered, never merely because the
    /// installation ships it as a plain dependency.
    pub fn list_bundles(&self) -> Result<Vec<BundleInfo>, String> {
        self.list_bundles_named(None)
    }

    /// The `list_bundles` records of the packages in `only`, reading no other
    /// package.
    pub fn list_bundles_named(&self, only: Option<&BTreeSet<String>>) -> Result<Vec<BundleInfo>, String> {
        let manifest = read_profile_manifest("dsh", &self.config.profile_dir)?;
        let selected = manifest.bundles();
        let recorded = ordered_dependencies(&self.config.profile_dir)?;
        let recorded_specs: BTreeMap<String, String> = recorded.iter().cloned().collect();
        let installation_dependencies = installation_dependency_names(&self.config.install_anchor)?;
        let installation_names: BTreeSet<&str> = installation_dependencies
            .iter()
            .map(String::as_str)
            .collect();
        let catalog: BTreeMap<String, OfficialCatalogEntry> = self
            .config
            .official_catalog
            .iter()
            .map(|entry| (entry.package_name.clone(), entry.clone()))
            .collect();
        let mut names: Vec<String> = Vec::new();
        let mut seen = BTreeSet::new();
        for name in selected
            .iter()
            .cloned()
            .chain(recorded.iter().map(|(name, _)| name.clone()))
            .chain(installation_dependencies.iter().cloned())
            .chain(
                self.config
                    .official_catalog
                    .iter()
                    .map(|entry| entry.package_name.clone()),
            )
        {
            if only.is_none_or(|only| only.contains(&name)) && seen.insert(name.clone()) {
                names.push(name);
            }
        }
        let exemptions = read_profile_version_exemptions(&self.config.profile_dir);
        let packages = PluginPackages::new(PluginPackagesConfig { resolution: None });
        let live = self.live_entry_ids();
        let mut bundles = Vec::new();
        for name in names {
            let installed = recorded_specs.contains_key(&name);
            let optional = self.config.optional_bundles.contains(&name);
            let enabled = selected.contains(&name);
            let shipped = installation_names.contains(name.as_str());
            let offered = catalog.get(&name);
            let official = optional || offered.is_some();
            let catalog_meta = offered.and_then(|entry| entry.meta.clone());
            if dsh_boot_app_boot::units::u093a::startup_links::unreadable(&self.config.profile_dir, &name) {
                bundles.push(BundleInfo {
                    name,
                    official,
                    availability: BundleAvailability::Profile,
                    install_target: None,
                    version: None,
                    meta: catalog_meta,
                    description: None,
                    listed_by_default: None,
                    enabled,
                    installed,
                    source: None,
                    optional,
                    removable: !shipped && (installed || enabled),
                    update: None,
                    read_only_reason: None,
                    error: Some(ManagementError::new(ManagementErrorCode::UnreadableAtStartup)),
                    rows: Vec::new(),
                    overrides: Vec::new(),
                });
                continue;
            }
            let mut install_target = None;
            let mut target_error = None;
            if offered.is_some() {
                match official_bundle_install_target(
                    &name,
                    &self.config.install_anchor,
                    &self.config.runtime_version,
                ) {
                    Ok(target) => install_target = Some(target),
                    Err(error) => target_error = Some(ManagementError::operation(error)),
                }
            }
            if offered.is_some() && !installed && !shipped {
                // An offered bundle the installation does not carry is listed
                // from its catalog metadata alone, without a manifest read.
                let mut error = None;
                let mut listed_by_default = None;
                if let Some(entry) = offered {
                    error = platform_error(entry.platforms.as_ref());
                    if error.as_ref().is_some_and(|e| e.code == ManagementErrorCode::UnsupportedPlatform) {
                        listed_by_default = Some(false);
                    }
                }
                if error.is_none() {
                    error = target_error;
                }
                if error.is_none() && enabled {
                    error = Some(ManagementError::new(ManagementErrorCode::NotBundle));
                }
                bundles.push(BundleInfo {
                    name,
                    official,
                    availability: BundleAvailability::Missing,
                    install_target,
                    version: None,
                    meta: catalog_meta,
                    description: None,
                    listed_by_default,
                    enabled,
                    installed,
                    source: None,
                    optional,
                    removable: enabled,
                    update: None,
                    read_only_reason: None,
                    error,
                    rows: Vec::new(),
                    overrides: Vec::new(),
                });
                continue;
            }
            let owned = installed && !shipped;
            let removable = owned || (enabled && !installed && !shipped);
            let package_dir = resolve_bundle_dir(
                "dsh",
                &name,
                &self.config.install_anchor,
                &self.config.profile_dir,
            )
            .ok();
            let info = package_dir
                .as_ref()
                .and_then(|dir| read_profile_manifest("dsh", dir).ok());
            let is_bundle = info
                .as_ref()
                .and_then(|info| info.bundle())
                .and_then(|bundle| bundle.get("patch"))
                .is_some();
            if !is_bundle {
                // A dependency without a bundle patch is listed, as a
                // `not-bundle` problem, only while it is selected or offered.
                if enabled || offered.is_some() {
                    let availability = if info.is_some() {
                        if shipped {
                            BundleAvailability::Installation
                        } else {
                            BundleAvailability::Profile
                        }
                    } else {
                        BundleAvailability::Missing
                    };
                    let error =
                        target_error.or(Some(ManagementError::new(ManagementErrorCode::NotBundle)));
                    bundles.push(BundleInfo {
                        name,
                        official,
                        availability,
                        install_target,
                        version: None,
                        meta: catalog_meta,
                        description: None,
                        listed_by_default: None,
                        enabled,
                        installed,
                        source: None,
                        optional,
                        removable,
                        update: None,
                        read_only_reason: None,
                        error,
                        rows: Vec::new(),
                        overrides: Vec::new(),
                    });
                }
                continue;
            }
            let (Some(package_dir), Some(info)) = (package_dir, info) else {
                continue;
            };
            let availability = if shipped {
                BundleAvailability::Installation
            } else {
                BundleAvailability::Profile
            };
            let mut version = info.version.clone();
            let mut listed_by_default = info
                .bundle()
                .and_then(|bundle| bundle.get("listedByDefault"))
                .and_then(Value::as_bool);
            // A bundle the runtime cannot carry is reported through the catch-shaped
            // row: catalog metadata and version, no rows, and the failure as `error`.
            let mut compatibility_error = None;
            match evaluate_plugin_compatibility(
                &serde_json::to_value(&info).unwrap_or(Value::Null),
                &exemptions,
                &self.config.runtime_version,
            ) {
                Ok(Some(issue)) if !issue.exempted => {
                    compatibility_error = Some(ManagementError {
                        code: ManagementErrorCode::IncompatibleVersion,
                        platforms: None,
                        diagnostic: None,
                        incompatible: Some(vec![IncompatiblePlugin {
                            name: issue.name,
                            version: issue.version,
                            runtime_version: issue.runtime_version,
                            requirements: issue.requirements,
                        }]),
                    });
                }
                Ok(_) => {}
                Err(problem) => compatibility_error = Some(ManagementError::operation(problem)),
            }
            if let Some(failure) = compatibility_error {
                if enabled || installed || optional || offered.is_some() {
                    let error = target_error.or(Some(failure));
                    bundles.push(BundleInfo {
                        name,
                        official,
                        availability,
                        install_target,
                        version: version.take(),
                        meta: catalog_meta,
                        description: None,
                        listed_by_default,
                        enabled,
                        installed,
                        source: None,
                        optional,
                        removable,
                        update: None,
                        read_only_reason: None,
                        error,
                        rows: Vec::new(),
                        overrides: Vec::new(),
                    });
                }
                continue;
            }
            let mut error = target_error;
            let meta = match catalog_meta {
                Some(meta) => Some(meta),
                None => url::Url::from_file_path(package_dir.join("package.json"))
                    .ok()
                    .and_then(|parent| packages.meta_of(&name, parent.as_str()))
                    .and_then(|meta| serde_json::to_value(meta).ok()),
            };
            let description = info
                .extra
                .get("description")
                .and_then(Value::as_str)
                .filter(|text| !text.is_empty())
                .map(str::to_owned);
            if let Some(problem) = platform_error(info.bundle().and_then(|bundle| bundle.get("platforms"))) {
                if problem.code == ManagementErrorCode::UnsupportedPlatform {
                    listed_by_default = Some(false);
                }
                error = Some(problem);
            }
            let (rows, overrides) = self
                .declared_rows(&package_dir, &info, &packages, &live)
                .unwrap_or_default();
            let read_only = if rows
                .iter()
                .any(|row| self.config.protected_plugins.contains(&row.module_name))
            {
                Some(ReadOnlyReason::ManagementRequired)
            } else {
                None
            };
            let source = owned.then(|| {
                dependency_spec(
                    &name,
                    &recorded_specs[&name],
                    &self.config.profile_dir,
                    version.as_deref().map(|_| name.as_str()),
                )
            });
            let update = source.as_ref().and_then(|source| {
                parse_install_spec(source)
                    .ok()
                    .and_then(|parsed| match parsed {
                        ParsedInstallSpec::Git { .. } => Some(BundleUpdateKind::Git),
                        ParsedInstallSpec::Registry { .. } => Some(BundleUpdateKind::Registry),
                        ParsedInstallSpec::Path { .. } | ParsedInstallSpec::Tarball { .. } => None,
                    })
            });
            bundles.push(BundleInfo {
                name,
                official,
                availability,
                install_target,
                version,
                meta,
                description,
                listed_by_default,
                enabled,
                installed,
                source,
                optional,
                removable: removable && read_only.is_none(),
                update,
                read_only_reason: read_only,
                error,
                rows,
                overrides,
            });
        }
        Ok(bundles)
    }

    /// Read the configured first registry, fallbacks, and the one pnpm itself resolves.
    pub async fn registries(&self) -> Result<PluginRegistries, String> {
        Ok(PluginRegistries {
            registry: self.config.registry.clone(),
            fallback_registries: self.config.fallback_registries.clone(),
            resolved: read_profile_registry(
                &self.config.profile_dir,
                Some(self.config.pnpm_command.as_str()),
                &[],
                &BTreeMap::new(),
                self.config.inspect_timeout_ms,
                Some(&self.lifetime),
                None,
            )
            .await?,
        })
    }

    async fn package_registry_plan(
        &self,
        requested: Option<&RegistryValue>,
        package_name: Option<&str>,
        cancellation: &OperationCancellation,
    ) -> Vec<RegistryValue> {
        let first = requested.unwrap_or(&self.config.registry);
        let resolved = if first.is_none() && package_name.is_some() && !self.config.fallback_registries.is_empty() {
            read_profile_registry(
                &self.config.profile_dir,
                Some(self.config.pnpm_command.as_str()),
                &[],
                &BTreeMap::new(),
                self.config.inspect_timeout_ms,
                Some(cancellation),
                package_name,
            )
            .await
            .ok()
            .flatten()
        } else {
            None
        };
        let configured = PluginRegistries {
            registry: self.config.registry.clone(),
            fallback_registries: self.config.fallback_registries.clone(),
            resolved,
        };
        registry_plan(requested, &configured).unwrap_or_else(|_| vec![first.clone()])
    }

    /// Read what a spec names before installing it.
    pub async fn inspect(
        &self,
        spec: &str,
        options: Option<InspectOptions>,
    ) -> PluginSpecInspection {
        let parsed = match parse_install_spec(spec) {
            Ok(parsed) => parsed,
            Err(error) => {
                return PluginSpecInspection::refused(
                    PluginInspectProblem::InvalidSpec,
                    error.reason,
                );
            }
        };
        let Ok((selected, dependencies)) = self.selected_and_dependencies() else {
            return PluginSpecInspection::refused(
                PluginInspectProblem::Unknown,
                "the profile manifest cannot be read",
            );
        };
        let installation_dependencies = fs::read_to_string(&self.config.install_anchor)
            .ok()
            .and_then(|text| serde_json::from_str::<Value>(&text).ok())
            .and_then(|value| {
                value
                    .get("dependencies")
                    .and_then(Value::as_object)
                    .cloned()
            })
            .unwrap_or_default();
        let known: BTreeSet<String> = selected
            .into_iter()
            .chain(dependencies.keys().cloned())
            .chain(installation_dependencies.keys().cloned())
            .collect();
        let package_name = match &parsed {
            ParsedInstallSpec::Registry { name, .. } => Some(name.as_str()),
            _ => None,
        };
        let requested = options.and_then(|options| options.registry);
        let plan = self.package_registry_plan(requested.as_ref(), package_name, &self.lifetime).await;
        let registry = plan.first().cloned().unwrap_or(None);
        match parsed {
            ParsedInstallSpec::Git { host, .. } => PluginSpecInspection::Accepted {
                kind: InstallSpecKind::Git,
                name: None,
                version: None,
                description: None,
                bundle: None,
                registry,
                host: Some(host),
            },
            ParsedInstallSpec::Tarball { path, host, .. } => {
                if path
                    .as_ref()
                    .is_some_and(|path| !PathBuf::from(path).exists())
                {
                    return PluginSpecInspection::refused(
                        PluginInspectProblem::NotAPackage,
                        "the tarball does not exist",
                    );
                }
                PluginSpecInspection::Accepted {
                    kind: InstallSpecKind::Tarball,
                    name: None,
                    version: None,
                    description: None,
                    bundle: None,
                    registry,
                    host,
                }
            }
            ParsedInstallSpec::Path { path, .. } => {
                if !PathBuf::from(&path).exists() {
                    return PluginSpecInspection::refused(
                        PluginInspectProblem::NotAPackage,
                        "the path does not exist",
                    );
                }
                let text = match fs::read_to_string(PathBuf::from(&path).join("package.json")) {
                    Ok(text) => text,
                    Err(error) => {
                        return PluginSpecInspection::refused(
                            PluginInspectProblem::NotAPackage,
                            format!("no readable package.json at the path: {error}"),
                        );
                    }
                };
                let value: Value = match serde_json::from_str(&text) {
                    Ok(value) => value,
                    Err(error) => {
                        return PluginSpecInspection::refused(
                            PluginInspectProblem::NotAPackage,
                            format!("no readable package.json at the path: {error}"),
                        );
                    }
                };
                let name = value.get("name").and_then(Value::as_str).map(str::to_owned);
                let Some(name) = name else {
                    return PluginSpecInspection::refused(
                        PluginInspectProblem::NotAPackage,
                        "the package.json names no package",
                    );
                };
                if known.contains(&name) {
                    return PluginSpecInspection::refused(
                        PluginInspectProblem::AlreadyInstalled,
                        format!("{name} is already installed"),
                    );
                }
                let bundle = value.pointer("/dsh/bundle").is_some();
                if !bundle {
                    return PluginSpecInspection::refused(
                        PluginInspectProblem::NotABundle,
                        format!("{name} declares no dsh.bundle"),
                    );
                }
                PluginSpecInspection::Accepted {
                    kind: InstallSpecKind::Path,
                    name: Some(name),
                    version: value
                        .get("version")
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                    description: value
                        .get("description")
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                    bundle: Some(true),
                    registry,
                    host: None,
                }
            }
            ParsedInstallSpec::Registry { spec, name, .. } => {
                if known.contains(&name) {
                    return PluginSpecInspection::refused(
                        PluginInspectProblem::AlreadyInstalled,
                        format!("{name} is already installed"),
                    );
                }
                let fields: Vec<String> = ["name", "version", "description", "dsh"]
                    .iter()
                    .map(|s| s.to_string())
                    .collect();
                let mut attempts = Vec::new();
                for registry in plan.clone() {
                    let answer = view_profile_package(
                        &self.config.profile_dir,
                        &spec,
                        &PackageViewOptions {
                            command: Some(self.config.pnpm_command.clone()),
                            args: vec![],
                            env: BTreeMap::new(),
                            cancellation: Some(self.lifetime.clone()),
                            timeout_ms: self.config.inspect_timeout_ms,
                            registry: Some(registry.clone()),
                            fields: fields.clone(),
                        },
                    )
                    .await;
                    let Ok(answer) = answer else { continue };
                    if answer.exit_code == Some(0) {
                        if let Ok(value) = serde_json::from_str::<Value>(&answer.stdout) {
                            let value = match value {
                                Value::Array(mut rows) => rows.pop().unwrap_or(Value::Null),
                                value => value,
                            };
                            let facts = version_facts(
                                &value,
                                &name,
                                value.get("version").and_then(Value::as_str).unwrap_or(""),
                            );
                            if !facts.bundle {
                                return PluginSpecInspection::Refused {
                                    problem: PluginInspectProblem::NotABundle,
                                    reason: format!("{name} declares no dsh.bundle"),
                                    registries: Some(plan),
                                };
                            }
                            let answer_name = value
                                .get("name")
                                .and_then(Value::as_str)
                                .unwrap_or(&name)
                                .to_owned();
                            let answer_version = value
                                .get("version")
                                .and_then(Value::as_str)
                                .map(str::to_owned);
                            let answer_description = value
                                .get("description")
                                .and_then(Value::as_str)
                                .map(str::to_owned);
                            return PluginSpecInspection::Accepted {
                                kind: InstallSpecKind::Registry,
                                name: Some(answer_name),
                                version: answer_version,
                                description: answer_description,
                                bundle: Some(true),
                                registry,
                                host: None,
                            };
                        }
                    }
                    attempts.push(registry);
                }
                PluginSpecInspection::Refused {
                    problem: PluginInspectProblem::NotFound,
                    reason: format!("no registry names {spec}"),
                    registries: Some(attempts),
                }
            }
        }
    }

    /// Run a persistent bundle/profile enablement change.
    pub(super) async fn apply_set_bundle_enabled(
        &self,
        name: &str,
        enabled: bool,
    ) -> Result<ChangeResult, String> {
        self.locked(|| async {
            let changed = match self.persist_bundle_selection(name, enabled) {
                Ok(changed) => changed,
                Err(error) => {
                    return Ok(self.failed_result(ChangeStage::Enable, name, error));
                }
            };
            let mut result = self.success_result(ChangeStage::Enable, name, Some(enabled));
            result.changed = changed;
            let required = if enabled {
                self.bundle_row_ids(name)
            } else {
                Vec::new()
            };
            self.apply_reload(&mut result, &required).await;
            self.emit_changed(&result, PluginChangeReason::Bundle);
            Ok(result)
        })
        .await
    }

    /// Write one plugin enablement override through the comment-preserving patch editor.
    pub(super) async fn apply_set_plugin_enabled(
        &self,
        entry_id: &str,
        enabled: bool,
    ) -> Result<ChangeResult, String> {
        let inventory = self.list_plugins().unwrap_or_default();
        let Some(entry) = inventory.iter().find(|entry| entry.entry_id == entry_id) else {
            return Ok(self.failed_result(
                ChangeStage::Enable,
                entry_id,
                ManagementError::new(ManagementErrorCode::UnknownPlugin),
            ));
        };
        if entry.read_only_reason == Some(ReadOnlyReason::ManagementRequired) {
            return Ok(self.failed_result(
                ChangeStage::Enable,
                entry_id,
                ManagementError::new(ManagementErrorCode::ManagementRequired),
            ));
        }
        let Some(patch_id) = entry.patch_id.clone() else {
            return Ok(self.failed_result(
                ChangeStage::Enable,
                entry_id,
                ManagementError::new(ManagementErrorCode::Unaddressable),
            ));
        };
        self.locked(|| async {
            match write_plugin_enabled(
                &self.profile_patch_context(),
                &patch_id,
                &entry.module_name,
                enabled,
            )
            .await
            {
                Ok(changed) => {
                    let mut result =
                        self.success_result(ChangeStage::Enable, entry_id, Some(enabled));
                    result.changed = changed;
                    let required: &[String] = if enabled {
                        std::slice::from_ref(&patch_id)
                    } else {
                        &[]
                    };
                    self.apply_reload(&mut result, required).await;
                    // A higher-priority overlay can keep the row in its previous
                    // state after a reload that applied; the saved change is then
                    // reported as overridden rather than applied, as the oracle
                    // does. A reload that reported a restart reason leaves the
                    // row in its previous state too, but the change is saved and
                    // pending rather than overridden, so it keeps that outcome.
                    if result.application == ChangeApplication::Applied
                        && self.hmr.is_some()
                        && self
                            .list_plugins()
                            .unwrap_or_default()
                            .iter()
                            .find(|entry| entry.entry_id == entry_id)
                            .map(|entry| entry.enabled)
                            != Some(enabled)
                    {
                        result.application = ChangeApplication::Overridden;
                        result.restart_reason = None;
                    }
                    self.emit_changed(&result, PluginChangeReason::Plugin);
                    Ok(result)
                }
                Err(error) => Ok(self.failed_result(
                    ChangeStage::Enable,
                    entry_id,
                    ManagementError::operation(error),
                )),
            }
        })
        .await
    }

    /// Install a bundle through pnpm, including cancellation bookkeeping and result classification.
    ///
    /// Oracle `installBundle` shape: a run that fails, is cancelled, or adds a
    /// package that fails validation restores `package.json` and `pnpm-lock.yaml`
    /// as they were, and the same files go back between one registry's attempt
    /// and the next. Downloaded module files can stay.
    pub(super) async fn apply_install_bundle(
        &self,
        spec: &str,
        options: Option<InstallBundleOptions>,
        holds_lock: bool,
    ) -> Result<ChangeResult, String> {
        let options = options.unwrap_or_default();
        let requested_enabled = options.enabled != Some(false);
        if spec.trim().is_empty() || spec.starts_with('-') || parse_install_spec(spec).is_err() {
            let mut result = self.failed_result(
                ChangeStage::Install,
                spec,
                ManagementError::new(ManagementErrorCode::InvalidSpec),
            );
            result.enabled = Some(requested_enabled);
            return Ok(result);
        }
        let request_id = options.request_id.clone();
        let cancellation = self.lifetime.child();
        let registration = request_id.as_ref().and_then(|id| {
            let mut installs = self.installs.lock().ok()?;
            let (result, _) = watch::channel(None);
            installs.insert(
                id.clone(),
                InstallControl {
                    cancellation: cancellation.clone(),
                    applying: false,
                    result: result.clone(),
                },
            );
            Some(ActiveInstall { installs: &self.installs, id, result })
        });
        let active = registration.as_ref();
        let operation_id = request_id.as_ref();
        let this = self;
        // One lock for the whole installation: undoing it puts back the profile
        // files read here, which nothing else may have changed since.
        let installation = async move {
            let running = cancellation.begin();
            let before_disk = this.disk_state().unwrap_or_default();
            // A stop that landed before the operation starts no run with a dead signal.
            if cancellation.is_cancelled() {
                let mut result = ChangeResult::initial(ChangeStage::Install, spec, this.config.hmr);
                result.application = ChangeApplication::Cancelled;
                result.restart_reason = None;
                return Ok(result);
            }
            let before_dependencies =
                ordered_dependencies(&this.config.profile_dir).unwrap_or_default();
            // With HMR an installed package would be removed before another
            // version is installed, so its plugins stop first; a repeated
            // installation is refused instead, before approvals write anything.
            if this.config.hmr
                && let Some(known) =
                    spec_package_name(spec, &before_dependencies, &this.config.profile_dir)
                && before_dependencies.iter().any(|(name, _)| name == &known)
            {
                return Ok(this.failed_result(
                    ChangeStage::Install,
                    spec,
                    ManagementError::new(ManagementErrorCode::AlreadyInstalled),
                ));
            }
            if let Some(approved) = options.approved_builds.clone() {
                if let Err(error) = approve_builds(&this.config.profile_dir, &approved) {
                    return Ok(this.failed_result(
                        ChangeStage::Install,
                        spec,
                        ManagementError::operation(error),
                    ));
                }
            }
            let files = match read_restored_files(&this.config.profile_dir) {
                Ok(files) => files,
                Err(error) => {
                    return Ok(this.failed_result(
                        ChangeStage::Install,
                        spec,
                        ManagementError::operation(error),
                    ));
                }
            };
            // Everything the attempts and the post-install validation leave
            // behind is undone as the oracle's catch undoes it: the profile
            // files go back as they were before the outcome is reported.
            let validation = this
                .attempt_and_validate(
                    spec,
                    &options,
                    &cancellation,
                    &before_dependencies,
                    &files,
                    operation_id,
                )
                .await;
            let validation = match validation {
                Ok(_) if !active.map_or_else(|| !cancellation.is_cancelled(), ActiveInstall::begin_applying) => {
                    let mut result = ChangeResult::initial(ChangeStage::Install, spec, this.config.hmr);
                    result.application = ChangeApplication::Cancelled;
                    result.restart_reason = None;
                    Err(result)
                }
                other => other,
            };
            let validated = match validation {
                Ok(validated) => validated,
                Err(mut result) => {
                    if let Err(error) = restore_profile_files(&files).await {
                        result.application = ChangeApplication::Failed;
                        result.error = Some(ManagementError::operation(error));
                        result.failed_at = None;
                        result.pending_builds = None;
                    }
                    result.changed = this
                        .disk_state()
                        .map(|after| after != before_disk)
                        .unwrap_or(false);
                    return Ok(result);
                }
            };
            // Once pnpm has exited and the bundle is being applied, the run
            // cannot be stopped any more. Applying it can end this manager,
            // which waits for the operations still under way.
            drop(running);
            if let Some(id) = operation_id {
                this.emit_event(
                    PLUGIN_MANAGER_INSTALL_STATE_EVENT,
                    serde_json::json!({"requestId": id, "phase": "applying"}),
                );
            }
            let InstallValidation {
                name,
                version,
                package,
                registries,
            } = validated;
            let mut result =
                ChangeResult::initial(ChangeStage::Enable, name.clone(), this.config.hmr);
            result.enabled = Some(options.enabled != Some(false));
            result.registries = Some(registries);
            result.package_result = Some(package);
            result.bundle = Some(name.clone());
            result.version = version;
            result.approved_builds = options.approved_builds.clone();
            // Failures of the selection or the application itself keep the
            // installed dependency: nothing is restored once validation passed.
            if options.enabled != Some(false)
                && let Err(error) = this.persist_bundle_selection(&name, true)
            {
                result.application = ChangeApplication::Failed;
                result.restart_reason = None;
                result.error = Some(error);
                result.changed = this
                    .disk_state()
                    .map(|after| after != before_disk)
                    .unwrap_or(false);
                return Ok(result);
            }
            // Without HMR the replaced package's plugins keep running until the
            // restart the result already reports, so nothing is reconciled.
            let reinstall_without_hmr =
                before_dependencies.iter().any(|(dep, _)| dep == &name) && !this.config.hmr;
            if !reinstall_without_hmr {
                let selected = read_profile_manifest("dsh", &this.config.profile_dir)
                    .map(|manifest| manifest.bundles().iter().any(|bundle| bundle == &name))
                    .unwrap_or(false);
                let required = if selected {
                    this.bundle_row_ids(&name)
                } else {
                    Vec::new()
                };
                this.apply_reload(&mut result, &required).await;
            }
            result.changed = this
                .disk_state()
                .map(|after| after != before_disk)
                .unwrap_or(false);
            if result.application != ChangeApplication::RestartRequired {
                result.restart_reason = None;
            }
            Ok::<ChangeResult, String>(result)
        };
        let mut outcome = if holds_lock {
            installation.await
        } else {
            self.locked(move || installation).await
        };
        if let Ok(result) = &mut outcome {
            result.enabled = Some(requested_enabled);
        }
        if let Some(active) = registration {
            let settled = match &outcome {
                Ok(result) => result.clone(),
                Err(error) => {
                    let mut failure = self.failed_result(ChangeStage::Install, spec, ManagementError::operation(error));
                    failure.enabled = Some(requested_enabled);
                    failure
                }
            };
            active.result.send_replace(Some(settled));
        }
        if let Ok(result) = &outcome {
            self.emit_changed(result, PluginChangeReason::Install);
        }
        outcome
    }

    /// The registry attempts and the post-install validation of one
    /// installation, ending before the bundle is applied. Every failure answer
    /// is the oracle catch's: the caller restores the profile files for it.
    async fn attempt_and_validate(
        &self,
        spec: &str,
        options: &InstallBundleOptions,
        cancellation: &OperationCancellation,
        before_dependencies: &[(String, String)],
        files: &[(PathBuf, Option<String>)],
        request_id: Option<&PluginInstallRequestId>,
    ) -> Result<InstallValidation, ChangeResult> {
        let failure = |error: ManagementError,
                       registries: &[RegistryValue],
                       package: Option<PackageResult>,
                       failed_at: Option<FailureLocation>| {
            let mut result = self.failed_result(ChangeStage::Install, spec, error);
            result.registries = Some(registries.to_vec());
            result.package_result = package;
            result.failed_at = failed_at;
            result.approved_builds = options.approved_builds.clone();
            result
        };
        let cancelled = |registries: &[RegistryValue], package: Option<PackageResult>| {
            let mut result = ChangeResult::initial(ChangeStage::Install, spec, self.config.hmr);
            result.application = ChangeApplication::Cancelled;
            result.restart_reason = None;
            result.registries = Some(registries.to_vec());
            result.package_result = package;
            result.approved_builds = options.approved_builds.clone();
            result
        };
        let parsed = parse_install_spec(spec).unwrap_or(ParsedInstallSpec::Registry {
            spec: spec.into(),
            name: spec.into(),
            range: None,
        });
        let install_spec = self
            .choose_git_install_spec(spec, &parsed, cancellation)
            .await;
        if cancellation.is_cancelled() {
            return Err(cancelled(&[], None));
        }
        let parsed_for_failure =
            parse_install_spec(&install_spec).unwrap_or_else(|_| parsed.clone());
        let package_name = match &parsed_for_failure {
            ParsedInstallSpec::Registry { name, .. } => Some(name.as_str()),
            _ => None,
        };
        let plan = self.package_registry_plan(options.registry.as_ref(), package_name, cancellation).await;
        let total = plan.len();
        let mut package_options = self.operation_options();
        package_options.cancellation = Some(cancellation.clone());
        package_options.expected = options.expected.clone();
        package_options.activate_new_bundles = Some(false);
        let mut registries_asked: Vec<RegistryValue> = Vec::new();
        let mut used: RegistryValue = None;
        let mut failed_at: Option<FailureLocation> = None;
        let mut last: Option<PackageResult> = None;
        for (index, registry) in plan.into_iter().enumerate() {
            if index > 0 {
                // One registry's attempt must not leave its half-written files
                // for the next one to install over.
                if let Err(error) = restore_profile_files(files).await {
                    return Err(failure(
                        ManagementError::operation(error),
                        &registries_asked,
                        last,
                        None,
                    ));
                }
            }
            if cancellation.is_cancelled() {
                return Err(cancelled(&registries_asked, last));
            }
            registries_asked.push(registry.clone());
            used = registry.clone();
            if let Some(id) = request_id {
                self.emit_event(
                    PLUGIN_MANAGER_INSTALL_STATE_EVENT,
                    serde_json::json!({
                        "requestId": id,
                        "phase": "installing",
                        "attempt": {"registry": registry, "index": index + 1, "total": total},
                    }),
                );
            }
            let mut args = vec![
                "add".into(),
                anchor_path_spec(&install_spec, &self.config.cwd),
            ];
            if options.save_exact == Some(true) {
                args.push("--save-exact".into());
            }
            args.extend(registry_arguments(&registry));
            let package = match self
                .run_logged(&args, &mut package_options, request_id, true)
                .await
            {
                Ok(package) => package,
                Err(error) => {
                    return Err(failure(
                        ManagementError::operation(error),
                        &registries_asked,
                        None,
                        None,
                    ));
                }
            };
            if cancellation.is_cancelled() {
                return Err(cancelled(&registries_asked, Some(package)));
            }
            // A compatibility refusal is the package's own answer, so no other
            // registry is asked; neither is one for a run that installed
            // another package, version, or no bundle where one was expected.
            if package.incompatible.is_some() {
                let mut error = ManagementError::new(ManagementErrorCode::IncompatibleVersion);
                error.incompatible = package.incompatible.clone();
                return Err(failure(error, &registries_asked, Some(package), None));
            }
            if let Some(unmet) = package.unmet {
                let code = match unmet {
                    PackageUnmet::NotBundle => ManagementErrorCode::NotBundle,
                    PackageUnmet::UnexpectedPackage => ManagementErrorCode::UnexpectedPackage,
                };
                return Err(failure(
                    ManagementError::new(code),
                    &registries_asked,
                    Some(package),
                    None,
                ));
            }
            if package.exit_code == 0 && package.timed_out != Some(true) {
                last = Some(package);
                break;
            }
            let kind = package.kind;
            let timed_out = package.timed_out == Some(true);
            let output = package.output.clone();
            last = Some(package);
            let Some(kind) = kind else { break };
            // What the last failed run could not reach; a later run that
            // succeeds leaves nothing to say.
            failed_at = None;
            // A run this manager terminated got no answer from the registry at
            // all, so no registry explains it.
            if timed_out {
                break;
            }
            let attribution = attribute_failure(kind, &output, &parsed_for_failure);
            if attribution != RegistryFailureAttribution::Other {
                failed_at = Some(match attribution {
                    RegistryFailureAttribution::Registry => FailureLocation::Registry,
                    _ => FailureLocation::SpecHost,
                });
            }
            if attribution != RegistryFailureAttribution::Registry || index == total - 1 {
                break;
            }
        }
        let Some(package) = last else {
            return Err(failure(
                ManagementError::operation("no registry was asked"),
                &registries_asked,
                None,
                None,
            ));
        };
        if package.exit_code != 0 || package.timed_out == Some(true) {
            let mut error = ManagementError::new(ManagementErrorCode::OperationError);
            error.diagnostic = Some(package.output.clone());
            let mut result = failure(error, &registries_asked, Some(package.clone()), failed_at);
            // pnpm-workspace.yaml is not restored, so the names it left
            // undecided, or reported as blocked, are offered for approval.
            result.pending_builds =
                record_pending_builds(&self.config.profile_dir, &package.output)
                    .ok()
                    .filter(|builds| !builds.is_empty());
            return Err(result);
        }
        // The installed direct dependencies are the ones this run added or
        // changed; anything else is an ambiguous answer the caller cannot act on.
        let after_dependencies = ordered_dependencies(&self.config.profile_dir).unwrap_or_default();
        let before: BTreeMap<&str, &str> = before_dependencies
            .iter()
            .map(|(name, spec)| (name.as_str(), spec.as_str()))
            .collect();
        let mut installed: Vec<String> = after_dependencies
            .iter()
            .filter(|(name, spec)| before.get(name.as_str()) != Some(&spec.as_str()))
            .map(|(name, _)| name.clone())
            .collect();
        // Without HMR a repeated installation can leave the saved dependency as
        // it was; the spec itself still names the package it reinstalls.
        if installed.is_empty()
            && let Some(local) =
                spec_package_name(spec, &after_dependencies, &self.config.profile_dir)
            && after_dependencies.iter().any(|(name, _)| name == &local)
        {
            installed.push(local);
        }
        if installed.len() != 1 {
            return Err(failure(
                ManagementError::new(ManagementErrorCode::AmbiguousInstall),
                &registries_asked,
                Some(package),
                None,
            ));
        }
        let name = installed.remove(0);
        let validated = (|| {
            let package_dir = resolve_bundle_dir(
                "dsh",
                &name,
                &self.config.install_anchor,
                &self.config.profile_dir,
            )
            .map_err(ManagementError::operation)?;
            let manifest = crate::units::u094c::operations::bundle_manifest(
                &name,
                &self.config.profile_dir,
                &self.config.install_anchor,
            )
            .map_err(ManagementError::operation)?;
            let Some(manifest) = manifest else {
                return Err(ManagementError::new(ManagementErrorCode::NotBundle));
            };
            let compatibility = evaluate_plugin_compatibility(
                &serde_json::to_value(&manifest).unwrap_or(Value::Null),
                &read_profile_version_exemptions(&self.config.profile_dir),
                &self.config.runtime_version,
            )
            .map_err(ManagementError::operation)?;
            if let Some(issue) = compatibility.filter(|issue| !issue.exempted) {
                let mut error = ManagementError::new(ManagementErrorCode::IncompatibleVersion);
                error.incompatible = Some(vec![IncompatiblePlugin {
                    name: issue.name,
                    version: issue.version,
                    runtime_version: issue.runtime_version,
                    requirements: issue.requirements,
                }]);
                return Err(error);
            }
            // The caller loads these patches next; one that cannot load is
            // refused here, while its modules can go back.
            if let Some(bundle) = manifest.bundle().cloned() {
                for file in
                    bundle_patch_paths(&package_dir, &bundle).map_err(ManagementError::operation)?
                {
                    load_overlay_patches("dsh", &file).map_err(ManagementError::operation)?;
                }
            }
            Ok(manifest.version.clone())
        })();
        let version = match validated {
            Ok(version) => version,
            Err(error) => {
                return Err(failure(error, &registries_asked, Some(package), None));
            }
        };
        if let Ok(mut installed_from) = self.installed_from.lock() {
            installed_from.insert(name.clone(), used);
        }
        Ok(InstallValidation {
            name,
            version,
            package,
            registries: registries_asked,
        })
    }

    /// Wait for an active installation this process owns. Accepted waiters keep
    /// its result after removal; new requests only see active installations.
    pub async fn wait_for_install(&self, request_id: &str) -> Option<ChangeResult> {
        let mut result = self.installs.lock().ok()?.get(request_id)?.result.subscribe();
        let settled = result.wait_for(Option::is_some).await.ok()?;
        settled.clone()
    }

    /// Request a stop. The installation reply reports when rollback has settled.
    pub fn cancel_install(&self, request_id: &str) -> PluginInstallCancellation {
        {
            let Ok(installs) = self.installs.lock() else {
                return PluginInstallCancellation::NotRunning;
            };
            let Some(control) = installs.get(request_id) else {
                return PluginInstallCancellation::NotRunning;
            };
            if control.applying {
                return PluginInstallCancellation::TooLate;
            }
            // The same lock guards the transition to applying.
            control.cancellation.cancel();
        }
        self.emit_event(
            PLUGIN_MANAGER_INSTALL_STATE_EVENT,
            serde_json::json!({"requestId": request_id, "phase": "cancelling"}),
        );
        PluginInstallCancellation::Cancelled
    }

    /// End every package run of this manager, whoever started it, and wait
    /// until stopped installations have put the profile files back. The wait
    /// is bounded: a run whose caller is gone restores nothing.
    pub async fn stop_package_runs(&self) {
        self.lifetime.cancel();
        let settled = self.lifetime.settled();
        let _ = dsh_prelude::tokio::time::timeout(STOP_WAIT, settled).await;
    }

    /// Unload, unselect, and remove a profile-owned bundle dependency.
    ///
    /// The oracle orders the resource lifecycle strictly: persistent selection
    /// is removed and the live composition is reconciled first, retained rows
    /// are re-checked before payload deletion, `pnpm remove` then deletes the
    /// dependency payload, and a second reconciliation publishes the generation
    /// whose package routes no longer contain the removed bundle. Both the file
    /// mutation and package command run inside this method's single profile
    /// write lock, so no second manager operation can observe the half-removed
    /// state. No payload bytes, generations, or routes are cached here; HMR and
    /// the Loader remain their owners.
    pub(super) async fn apply_remove_bundle(
        &self,
        name: &str,
        holds_lock: bool,
    ) -> Result<ChangeResult, String> {
        let removal = async {
            let before = match self.disk_state() {
                Ok(before) => before,
                Err(error) => {
                    return Ok(self.failed_result(
                        ChangeStage::Remove,
                        name,
                        ManagementError::operation(error),
                    ));
                }
            };
            let bundle = match self.list_bundles() {
                Ok(bundles) => bundles.into_iter().find(|bundle| bundle.name == name),
                Err(error) => {
                    return Ok(self.remove_failure(
                        before,
                        name,
                        ManagementError::operation(error),
                    ));
                }
            };
            let Some(bundle) = bundle else {
                return Ok(self.remove_failure(
                    before,
                    name,
                    ManagementError::new(ManagementErrorCode::NotRemovable),
                ));
            };
            if !bundle.removable {
                return Ok(self.remove_failure(
                    before,
                    name,
                    ManagementError::new(ManagementErrorCode::NotRemovable),
                ));
            }

            let contributions = if bundle.error.is_none() {
                bundle.rows.clone()
            } else {
                Vec::new()
            };
            if !self.config.hmr
                && (self
                    .config
                    .started_bundles
                    .iter()
                    .any(|bundle| bundle == name)
                    || self.contributions_in_use(&contributions))
            {
                return Ok(self.remove_failure(
                    before,
                    name,
                    ManagementError::new(ManagementErrorCode::StopProfile),
                ));
            }

            let mut result = ChangeResult::initial(ChangeStage::Remove, name, self.config.hmr);
            if bundle.enabled {
                if let Err(error) = self.persist_bundle_selection(name, false) {
                    return Ok(self.remove_failure(before, name, error));
                }
                self.apply_reload(&mut result, &[]).await;
                if result.application == ChangeApplication::Failed {
                    return Ok(self.finish_remove_result(before, result));
                }
            }

            // A higher-priority overlay can retain the same row after the
            // bundle layer is gone. Its fiber still owns services and routes,
            // so deleting the package payload would strand the running code.
            if self.contributions_in_use(&contributions) {
                return Ok(self.remove_failure(
                    before,
                    name,
                    ManagementError::new(ManagementErrorCode::BundleInUse),
                ));
            }
            if !bundle.installed {
                return Ok(self.finish_remove_result(before, result));
            }

            let mut package_options = self.operation_options();
            package_options.activate_new_bundles = Some(false);
            let registry = self
                .installed_from
                .lock()
                .ok()
                .and_then(|installed| installed.get(name).cloned())
                .unwrap_or_else(|| self.config.registry.clone());
            let mut args = vec!["remove".into(), name.to_owned()];
            if let Some(registry) = registry {
                args.push(format!("--config.registry={registry}"));
            }
            match run_profile_pnpm(&self.operation_context(), &args, &package_options).await {
                Ok(package) if package.exit_code == 0 && package.timed_out != Some(true) => {
                    if let Ok(mut installed) = self.installed_from.lock() {
                        installed.remove(name);
                    }
                    result.package_result = Some(package);
                    // Dependency removal changes package resolution even when
                    // no patch row remains. Reconcile again so the successor
                    // generation revokes the removed package routes and the
                    // retired generation can be collected by its owner.
                    self.apply_reload(&mut result, &[]).await;
                    Ok(self.finish_remove_result(before, result))
                }
                Ok(package) => {
                    let mut error = ManagementError::new(ManagementErrorCode::OperationError);
                    error.diagnostic = Some(package.output.clone());
                    result.application = ChangeApplication::Failed;
                    result.restart_reason = None;
                    result.error = Some(error);
                    result.package_result = Some(package);
                    Ok(self.finish_remove_result(before, result))
                }
                Err(error) => {
                    result.application = ChangeApplication::Failed;
                    result.restart_reason = None;
                    result.error = Some(ManagementError::operation(error));
                    Ok::<ChangeResult, String>(self.finish_remove_result(before, result))
                }
            }
        };
        if holds_lock {
            removal.await
        } else {
            self.locked(|| removal).await
        }
    }

    /// List newer versions of an installed registry bundle.
    /// The registry a request names, else the one `name` was installed from
    /// in this process.
    fn registry_for(&self, name: &str, requested: Option<RegistryValue>) -> Option<RegistryValue> {
        requested.or_else(|| {
            self.installed_from
                .lock()
                .ok()
                .and_then(|installed| installed.get(name).cloned())
        })
    }

    pub async fn list_versions(
        &self,
        name: &str,
        options: Option<ListVersionsOptions>,
    ) -> PluginVersionList {
        let bundles = match self.list_bundles() {
            Ok(bundles) => bundles,
            Err(error) => {
                return PluginVersionList::Refused {
                    problem: VersionListProblem::Unknown,
                    reason: error,
                    attempts: vec![],
                };
            }
        };
        let Some(bundle) = bundles.into_iter().find(|bundle| bundle.name == name) else {
            return PluginVersionList::Refused {
                problem: VersionListProblem::NotUpdatable,
                reason: format!("{name} is not an installed updatable bundle"),
                attempts: vec![],
            };
        };
        if bundle.update == Some(BundleUpdateKind::Git) {
            return PluginVersionList::Refused {
                problem: VersionListProblem::NotUpdatable,
                reason: format!("{name} is installed from Git, which lists no versions"),
                attempts: vec![],
            };
        }
        let Some(installed) = bundle.version else {
            return PluginVersionList::Refused {
                problem: VersionListProblem::NotUpdatable,
                reason: format!("{name} is not installed"),
                attempts: vec![],
            };
        };
        let requested = self.registry_for(name, options.and_then(|options| options.registry));
        let plan = self.package_registry_plan(requested.as_ref(), Some(name), &self.lifetime).await;
        let mut attempts = Vec::new();
        for registry in plan {
            let answer = view_profile_package(
                &self.config.profile_dir,
                name,
                &PackageViewOptions {
                    command: Some(self.config.pnpm_command.clone()),
                    args: vec![],
                    env: BTreeMap::new(),
                    cancellation: Some(self.lifetime.clone()),
                    timeout_ms: self.config.inspect_timeout_ms,
                    registry: Some(registry.clone()),
                    fields: VERSION_LIST_FIELDS
                        .iter()
                        .map(|field| field.to_string())
                        .collect(),
                },
            )
            .await;
            let Ok(answer) = answer else { continue };
            if answer.exit_code != Some(0) {
                attempts.push(RegistryAttempt {
                    registry,
                    problem: Some(RegistryAttemptProblem::NotFound),
                    reason: Some(answer.stderr),
                });
                continue;
            }
            // The registry that answered is listed as an attempt with no problem.
            attempts.push(RegistryAttempt {
                registry: registry.clone(),
                problem: None,
                reason: None,
            });
            let Ok(value) = serde_json::from_str::<Value>(&answer.stdout) else {
                return PluginVersionList::Refused {
                    problem: VersionListProblem::Unknown,
                    reason: "pnpm view answered no package".into(),
                    attempts,
                };
            };
            let newer = match newer_versions(&value, &installed) {
                Ok(newer) => newer,
                Err(reason) => {
                    return PluginVersionList::Refused {
                        problem: VersionListProblem::Unknown,
                        reason,
                        attempts,
                    };
                }
            };
            let total_newer = newer.len();
            let listed: Vec<_> = newer
                .into_iter()
                .take(self.config.version_list_limit)
                .collect();
            let omitted = total_newer.saturating_sub(listed.len());
            let exemptions = read_profile_version_exemptions(&self.config.profile_dir);
            let mut versions = Vec::new();
            for published in &listed {
                let spec = format!("{name}@{}", published.version);
                let detail = view_profile_package(
                    &self.config.profile_dir,
                    &spec,
                    &PackageViewOptions {
                        command: Some(self.config.pnpm_command.clone()),
                        args: vec![],
                        env: BTreeMap::new(),
                        cancellation: Some(self.lifetime.clone()),
                        timeout_ms: self.config.inspect_timeout_ms,
                        registry: Some(registry.clone()),
                        fields: VERSION_FIELDS
                            .iter()
                            .map(|field| field.to_string())
                            .collect(),
                    },
                )
                .await;
                let Ok(detail) = detail else { break };
                let Ok(answer) = serde_json::from_str::<Value>(&detail.stdout) else {
                    break;
                };
                let facts = version_facts(&answer, name, &published.version);
                let incompatible = evaluate_plugin_compatibility(
                    &facts.manifest,
                    &exemptions,
                    &self.config.runtime_version,
                )
                .ok()
                .flatten()
                .filter(|issue| !issue.exempted)
                .map(|issue| IncompatiblePlugin {
                    name: issue.name,
                    version: issue.version,
                    runtime_version: issue.runtime_version,
                    requirements: issue.requirements,
                });
                versions.push(PluginVersion {
                    version: published.version.clone(),
                    published_at: published.published_at.clone(),
                    tags: published.tags.clone(),
                    prerelease: published.prerelease,
                    deprecated: facts.deprecated,
                    bundle: facts.bundle,
                    incompatible,
                });
            }
            return PluginVersionList::Listed {
                installed,
                registry,
                attempts,
                versions,
                omitted,
            };
        }
        PluginVersionList::Refused {
            problem: VersionListProblem::Network,
            reason: format!("no registry could list {name}"),
            attempts,
        }
    }
    /// Replace an installed bundle with a newer version. Registry targets are
    /// checked before installation; Git targets must pin the same repository
    /// directory as the installed copy. HMR-capable hosts remove first so the
    /// old plugins stop, then restore the previous copy on failure.
    pub async fn update_bundle(
        &self,
        name: &str,
        version: &str,
        options: Option<UpdateBundleOptions>,
    ) -> PluginUpdateResult {
        let failed = |step: PluginUpdateResultStep, error: ManagementError, from: String| {
            let mut result = ChangeResult::initial(ChangeStage::Install, name, self.config.hmr);
            result.application = ChangeApplication::Failed;
            result.restart_reason = None;
            result.error = Some(error);
            PluginUpdateResult {
                from,
                to: version.to_owned(),
                step,
                result,
                restore: None,
            }
        };
        let announced = options
            .as_ref()
            .and_then(|options| options.request_id.clone());
        let announce = |step: &str| {
            if let Some(request_id) = &announced {
                self.emit_event(
                    PLUGIN_MANAGER_UPDATE_STATE_EVENT,
                    serde_json::json!({"requestId": request_id, "step": step}),
                );
            }
        };
        announce("checking");
        let bundles = match self.list_bundles() {
            Ok(bundles) => bundles,
            Err(error) => {
                return failed(
                    PluginUpdateResultStep::Check,
                    ManagementError::operation(error),
                    String::new(),
                );
            }
        };
        let Some(bundle) = bundles.into_iter().find(|bundle| bundle.name == name) else {
            return failed(
                PluginUpdateResultStep::Check,
                ManagementError::new(ManagementErrorCode::InvalidSpec),
                String::new(),
            );
        };
        let from = bundle.version.clone().unwrap_or_default();
        let valid = semver::Version::parse(version).ok();
        let installed = semver::Version::parse(&from).ok();
        if valid.is_none() || installed.is_none() || valid.as_ref() <= installed.as_ref() {
            return failed(
                PluginUpdateResultStep::Check,
                ManagementError {
                    code: ManagementErrorCode::InvalidSpec,
                    platforms: None,
                    diagnostic: Some(format!(
                        "{version} is not a version newer than the installed {from}"
                    )),
                    incompatible: None,
                },
                from,
            );
        }
        let options = options.unwrap_or_default();
        let (spec, save_exact) = if bundle.update == Some(BundleUpdateKind::Git) {
            let origin = bundle
                .source
                .as_deref()
                .and_then(crate::units::u094b::install_spec::pinned_git_origin);
            let pinned = options
                .spec
                .as_deref()
                .and_then(crate::units::u094b::install_spec::pinned_git_origin);
            let Some(spec) = options.spec.clone() else {
                return failed(
                    PluginUpdateResultStep::Check,
                    ManagementError {
                        code: ManagementErrorCode::InvalidSpec,
                        platforms: None,
                        diagnostic: Some(format!(
                            "{name} is installed from Git and updates only to a Git spec pinned to a full commit"
                        )),
                        incompatible: None,
                    },
                    from,
                );
            };
            if pinned.is_none() || origin.as_deref() != pinned.as_deref() {
                return failed(
                    PluginUpdateResultStep::Check,
                    ManagementError {
                        code: ManagementErrorCode::InvalidSpec,
                        platforms: None,
                        diagnostic: Some(format!(
                            "{spec} is not in the repository directory {name} is installed from, {}",
                            origin.unwrap_or_default()
                        )),
                        incompatible: None,
                    },
                    from,
                );
            }
            (spec, false)
        } else {
            if options.spec.is_some() {
                return failed(
                    PluginUpdateResultStep::Check,
                    ManagementError {
                        code: ManagementErrorCode::InvalidSpec,
                        platforms: None,
                        diagnostic: Some(format!(
                            "{name} is installed from a registry and updates only to {name}@{version}"
                        )),
                        incompatible: None,
                    },
                    from,
                );
            }
            (format!("{name}@{version}"), true)
        };
        // Asked before removal forgets where the installed version came from.
        let target_registry = self.registry_for(name, options.registry.clone());
        let previous_registry = self.registry_for(name, None);
        let target_options = InstallBundleOptions {
            enabled: Some(bundle.enabled),
            save_exact: Some(save_exact),
            request_id: options.request_id.clone(),
            approved_builds: None,
            registry: target_registry,
            expected: Some(ExpectedPackage {
                name: name.to_owned(),
                version: version.to_owned(),
            }),
        };
        if !self.config.hmr {
            announce("installing");
            return match self.install_bundle(&spec, Some(target_options)).await {
                Ok(result) => PluginUpdateResult {
                    from,
                    to: version.to_owned(),
                    step: PluginUpdateResultStep::Install,
                    result,
                    restore: None,
                },
                Err(error) => failed(
                    PluginUpdateResultStep::Install,
                    ManagementError::operation(error),
                    from,
                ),
            };
        }
        // A host that cannot be reached would fail the target and the
        // reinstallation alike, so nothing is removed.
        if bundle.update == Some(BundleUpdateKind::Git)
            && let Some(unreachable) = self.git_host_unreachable(&spec).await
        {
            let mut result = self.failed_result(
                ChangeStage::Install,
                name,
                ManagementError::operation(unreachable.output.clone()),
            );
            result.failed_at = Some(FailureLocation::SpecHost);
            result.package_result = Some(unreachable);
            return PluginUpdateResult {
                from,
                to: version.to_owned(),
                step: PluginUpdateResultStep::Check,
                result,
                restore: None,
            };
        }
        // One lock from reading the profile files until the update or its
        // undoing has ended.
        let replaced = self
            .locked(|| async {
                let record = match self.update_record(name, &from, &spec, version) {
                    Ok(record) => record,
                    Err(error) => {
                        return Ok(failed(
                            PluginUpdateResultStep::Check,
                            ManagementError::operation(error),
                            from.clone(),
                        ));
                    }
                };
                if let Err(error) = record.write(&self.config.profile_dir).await {
                    return Ok(failed(
                        PluginUpdateResultStep::Check,
                        ManagementError::operation(error),
                        from.clone(),
                    ));
                }
                announce("removing");
                let running = self.lifetime.begin();
                let removal = self.remove_bundle_held(name).await;
                drop(running);
                let removal = removal.unwrap_or_else(|error| {
                    self.failed_result(ChangeStage::Remove, name, ManagementError::operation(error))
                });
                if matches!(
                    removal.application,
                    ChangeApplication::Failed | ChangeApplication::Cancelled
                ) {
                    let restore = self
                        .put_back(&record, bundle.enabled, previous_registry.clone())
                        .await;
                    let mut result = removal;
                    let undone = restore.application != ChangeApplication::Failed;
                    result.changed = result.changed && !undone;
                    return Ok(PluginUpdateResult {
                        from: from.clone(),
                        to: version.to_owned(),
                        step: PluginUpdateResultStep::Remove,
                        result,
                        restore: (!undone).then(|| Box::new(restore)),
                    });
                }
                announce("installing");
                let result = self
                    .install_bundle_held(&spec, target_options)
                    .await
                    .unwrap_or_else(|error| {
                        self.failed_result(
                            ChangeStage::Install,
                            name,
                            ManagementError::operation(error),
                        )
                    });
                let mut restore = None;
                if matches!(
                    result.application,
                    ChangeApplication::Failed | ChangeApplication::Cancelled
                ) {
                    announce("restoring");
                    // A target that installed but failed to start stops
                    // before its files are replaced.
                    if result.stage == ChangeStage::Enable {
                        let _ = self.persist_bundle_selection(name, false);
                        let mut stopped = result.clone();
                        self.apply_reload(&mut stopped, &[]).await;
                    }
                    restore = Some(Box::new(
                        self.put_back(&record, bundle.enabled, previous_registry.clone())
                            .await,
                    ));
                } else {
                    update_record::discard(&self.config.profile_dir);
                }
                Ok(PluginUpdateResult {
                    from: from.clone(),
                    to: version.to_owned(),
                    step: PluginUpdateResultStep::Install,
                    result,
                    restore,
                })
            })
            .await;
        replaced.unwrap_or_else(|error| {
            failed(
                PluginUpdateResultStep::Remove,
                ManagementError::operation(error),
                from.clone(),
            )
        })
    }

    /// What a live update of `name` has to put back if it fails. The caller
    /// holds the profile's write lock.
    fn update_record(
        &self,
        name: &str,
        from: &str,
        spec: &str,
        version: &str,
    ) -> Result<UpdateRecord, String> {
        let installed = self
            .list_bundles()?
            .into_iter()
            .find(|bundle| bundle.name == name)
            .and_then(|bundle| bundle.version);
        if installed.as_deref() != Some(from) {
            return Err(format!("{name} is no longer at {from}"));
        }
        let mut files = read_restored_files(&self.config.profile_dir)?
            .into_iter()
            .map(|(_, content)| content);
        // A registry version is saved exactly; a Git spec as it was asked for.
        let target = if spec == format!("{name}@{version}") {
            version
        } else {
            spec
        };
        Ok(UpdateRecord {
            name: name.to_owned(),
            from: from.to_owned(),
            target: target.to_owned(),
            manifest: files.next().flatten(),
            lockfile: files.next().flatten(),
        })
    }

    /// Put the replaced version back and load it, answering as its
    /// installation would. The record stays while the files or packages do not.
    async fn put_back(
        &self,
        record: &UpdateRecord,
        enabled: bool,
        registry: Option<RegistryValue>,
    ) -> ChangeResult {
        let name = record.name.as_str();
        let mut result = ChangeResult::initial(ChangeStage::Enable, name, self.config.hmr);
        result.bundle = Some(name.to_owned());
        result.enabled = Some(enabled);
        let running = self.lifetime.begin();
        let restored = record
            .restore(&self.config.profile_dir, &self.operation_options())
            .await;
        drop(running);
        if let Err(error) = restored {
            result.application = ChangeApplication::Failed;
            result.restart_reason = None;
            result.error = Some(ManagementError::operation(error));
            return result;
        }
        update_record::discard(&self.config.profile_dir);
        result.version = Some(record.from.clone());
        if let (Ok(mut installed), Some(registry)) = (self.installed_from.lock(), registry) {
            installed.insert(name.to_owned(), registry);
        }
        let required = if enabled {
            self.bundle_row_ids(name)
        } else {
            Vec::new()
        };
        self.apply_reload(&mut result, &required).await;
        self.emit_changed(&result, PluginChangeReason::Install);
        result
    }

    fn local_detail_dir(&self, name: &str) -> Result<Option<PathBuf>, String> {
        let unknown = || format!("No such bundle: {name}");
        let profile = &self.config.profile_dir;
        let anchor = &self.config.install_anchor;
        let selected = read_profile_manifest("dsh", profile)?
            .bundles()
            .iter()
            .any(|entry| entry == name);
        let installed = ordered_dependencies(profile)?
            .iter()
            .any(|(entry, _)| entry == name);
        let shipped = installation_dependency_names(anchor)?
            .iter()
            .any(|entry| entry == name);
        let offered = self
            .config
            .official_catalog
            .iter()
            .any(|entry| entry.package_name == name);
        if !(selected || installed || shipped || offered) {
            return Err(unknown());
        }
        if offered && !installed && !shipped {
            return Ok(None);
        }
        let Some((dir, manifest)) = resolve_bundle_dir("dsh", name, anchor, profile)
            .ok()
            .and_then(|dir| {
                read_profile_manifest("dsh", &dir)
                    .ok()
                    .map(|manifest| (dir, manifest))
            })
        else {
            return if selected || offered {
                Ok(None)
            } else {
                Err(unknown())
            };
        };
        if !selected && !offered {
            if manifest
                .bundle()
                .and_then(|bundle| bundle.get("patch"))
                .is_none()
            {
                return Err(unknown());
            }
            if !installed && !self.config.optional_bundles.contains(name) {
                let compatibility = evaluate_plugin_compatibility(
                    &serde_json::to_value(&manifest).unwrap_or(Value::Null),
                    &read_profile_version_exemptions(profile),
                    &self.config.runtime_version,
                );
                if !compatibility.is_ok_and(|issue| issue.is_none_or(|issue| issue.exempted)) {
                    return Err(unknown());
                }
            }
        }
        Ok(Some(dir))
    }

    pub fn read_bundle_detail(&self, name: &str, language: &str) -> Result<BundleDetail, String> {
        let languages = language_chain(language).map_err(|error| error.to_string())?;
        let Some(root) = self.local_detail_dir(name)? else {
            return Ok(BundleDetail::None);
        };
        let document = read_package_document_local(root, "", &languages, 1024 * 1024)
            .map_err(|error| error.to_string())?;
        Ok(
            document.map_or(BundleDetail::None, |document| BundleDetail::Found {
                origin: match document.origin {
                    DocumentOrigin::Locale => BundleDetailOrigin::Locale,
                    DocumentOrigin::Readme => BundleDetailOrigin::Readme,
                },
                path: document.path,
                markdown: document.markdown,
            }),
        )
    }

    pub fn read_bundle_detail_image(
        &self,
        name: &str,
        document: &str,
        destination: &str,
    ) -> Result<Option<DetailImageResponse>, DetailFailure> {
        let Some(root) = self.local_detail_dir(name).ok().flatten() else {
            return Ok(None);
        };
        read_package_image_local(&root, document, destination, 5 * 1024 * 1024)
    }
}

/// Exact forwarded Host event names owned by the plugin manager.
pub const PLUGIN_MANAGER_CHANGED_EVENT: &str = "plugin-manager/changed";
pub const PLUGIN_MANAGER_INSTALL_LOG_EVENT: &str = "plugin-manager/install-log";
pub const PLUGIN_MANAGER_INSTALL_STATE_EVENT: &str = "plugin-manager/install-state";
pub const PLUGIN_MANAGER_UPDATE_STATE_EVENT: &str = "plugin-manager/update-state";
pub const PLUGIN_MANAGER_SERVICE_KEY: &str = "pluginManager";
pub const PROFILE_CONTEXT_SERVICE_KEY: &str = "profileContext";

/// Event publication seam. Implementations are owned by the Cordis remote/event
/// plane; the manager itself keeps no subscriber list and therefore no
/// unbounded subscriber or replay growth.
pub trait PluginManagerEventSink: Send + Sync {
    fn emit(&self, event: &'static str, payload: Value);
}

pub struct NullPluginManagerEvents;

impl PluginManagerEventSink for NullPluginManagerEvents {
    fn emit(&self, _: &'static str, _: Value) {}
}

/// Native event-plane adapter. Payloads are serialized values because the
/// wire allowlist, not this business service, owns their transport typing.
pub struct CordisPluginManagerEvents {
    plane: Arc<EventPlane>,
}

impl CordisPluginManagerEvents {
    pub fn new(plane: Arc<EventPlane>) -> Self {
        Self { plane }
    }
}

impl PluginManagerEventSink for CordisPluginManagerEvents {
    fn emit(&self, event: &'static str, payload: Value) {
        // Listener failures are deliberately non-fatal for the management
        // operation, matching fire-and-forget `ctx.emit` publication. The
        // oracle's variadic `ctx.emit(event, payload)` carries its arguments
        // as one array on the plane, which is the typing the forwarded-event
        // allowlist and every other native emitter share.
        let args = vec![payload];
        let _ = self.plane.event::<Vec<Value>>(event).emit(&args);
    }
}

/// Profile facts the oracle reads from `profileContext`. The composition root
/// owns construction; the manager never rediscoveres a different profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginManagerProfileContext {
    pub name: String,
    pub dir: PathBuf,
    pub patch_path: PathBuf,
    pub install_anchor: PathBuf,
    pub started_bundles: Vec<String>,
    pub cwd: PathBuf,
    pub home: PathBuf,
    pub overlay_paths: Vec<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub telemetry_disabled_env: Option<String>,
}

/// Live inventory facade supplied by the host plugin-inventory service. The
/// manager reads a snapshot for every list call rather than retaining a second
/// authority.
pub trait PluginInventoryFacade: Send + Sync {
    fn plugin_inventory(&self) -> Vec<PluginInfo>;

    /// The entry ids of [`Self::plugin_inventory`], for listings that need no
    /// titles or icons.
    fn entry_ids(&self) -> Vec<PluginEntryId> {
        self.plugin_inventory().into_iter().map(|entry| entry.entry_id).collect()
    }

    /// The plugins on disk changed: read titles and icons again.
    fn forget_metadata(&self) {}
}

/// Listings made this close together share the titles and icons they read. A
/// window asks for several at once when it opens, and each read looks every
/// package up on disk.
const METADATA_SHARED_FOR: std::time::Duration = std::time::Duration::from_secs(10);

/// Display metadata by module name, and when the first of it was read.
#[derive(Default)]
struct SharedMetadata(Mutex<Option<(std::time::Instant, HashMap<String, Option<Value>>)>>);

impl SharedMetadata {
    /// The metadata of `names`. Listings that come together wait for one read.
    fn of<'a>(
        &self,
        names: impl Iterator<Item = &'a str>,
        now: std::time::Instant,
        read: impl Fn(&str) -> Option<Value>,
    ) -> Vec<Option<Value>> {
        let mut shared = self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if shared.as_ref().is_some_and(|(since, _)| now.saturating_duration_since(*since) > METADATA_SHARED_FOR) {
            *shared = None;
        }
        let (_, known) = shared.get_or_insert_with(|| (now, HashMap::new()));
        names
            .map(|name| match known.get(name) {
                Some(meta) => meta.clone(),
                None => known.entry(name.to_owned()).or_insert(read(name)).clone(),
            })
            .collect()
    }

    fn forget(&self) {
        *self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
    }
}

/// Loader-backed inventory projection. The Loader service already owns the
/// bounded entry table; this facade translates it at each read and retains only
/// the display metadata, for [`METADATA_SHARED_FOR`].
struct LoaderPluginInventoryFacade {
    loader: dsh_vendor_loader::units::u101b::LoaderService,
    packages: Option<Arc<dsh_boot_app_boot::units::u093d::PluginPackages>>,
    parent_url: Option<String>,
    metadata: SharedMetadata,
}

impl LoaderPluginInventoryFacade {
    /// The titles and icons of `entries` without the trees among them.
    fn metadata_of(&self, entries: &[dsh_vendor_loader::units::u101b::LoaderEntrySnapshot]) -> Vec<Option<Value>> {
        self.metadata.of(
            entries.iter().filter(|entry| !entry.is_tree).map(|entry| entry.name.as_str()),
            std::time::Instant::now(),
            |name| {
                let meta = self.packages.as_ref()?.meta_of(name, self.parent_url.as_deref()?)?;
                serde_json::to_value(meta).ok()
            },
        )
    }

    /// Oracle `Entry.id` prefixes every config-tree row with the owning tree
    /// entry id, the `include` plugin for the profile composition, and group
    /// nesting contributes no additional segments, so live rows read
    /// `include:<row id>` regardless of group depth. The Rust loader keeps
    /// tree-local ids instead.
    fn listed_id(id: &str) -> PluginEntryId {
        if id == "include" || id.starts_with("include:") {
            return id.to_owned();
        }
        format!("include:{}", id.rsplit(':').next().unwrap_or(id))
    }
}

impl PluginInventoryFacade for LoaderPluginInventoryFacade {
    fn entry_ids(&self) -> Vec<PluginEntryId> {
        self.loader
            .entries()
            .iter()
            .filter(|entry| !entry.is_tree)
            .map(|entry| Self::listed_id(&entry.id))
            .collect()
    }

    fn forget_metadata(&self) {
        self.metadata.forget();
    }

    fn plugin_inventory(&self) -> Vec<PluginInfo> {
        let entries = self.loader.entries();
        let metadata = self.metadata_of(&entries);
        let disabled_groups = entries
            .iter()
            .filter(|entry| entry.is_tree && entry.disabled)
            .map(|entry| format!("{}:", entry.id))
            .collect::<Vec<_>>();
        entries
            .into_iter()
            .filter(|entry| !entry.is_tree)
            .zip(metadata)
            .map(|(entry, meta)| {
                let group_disabled = disabled_groups
                    .iter()
                    .any(|prefix| entry.id.starts_with(prefix));
                let entry_id = Self::listed_id(&entry.id);
                let fiber_phase = if entry.fiber_live {
                    Some(PluginFiberPhase::Active)
                } else if entry.failure_diagnostic.is_some() {
                    Some(PluginFiberPhase::Failed)
                } else if entry.pending.is_some() {
                    Some(PluginFiberPhase::Pending)
                } else {
                    None
                };
                // One that was left out after its crashes is on, and failed.
                let left_out = entry.disabled && entry.failure_diagnostic.is_some();
                PluginInfo {
                    entry_id,
                    module_name: entry.name,
                    meta,
                    enabled: (!entry.disabled || left_out) && !group_disabled,
                    fiber_phase,
                    diagnostic: entry.failure_diagnostic,
                    patch_id: None,
                    read_only_reason: None,
                }
            })
            .collect()
    }
}

/// Service key of a host-provided [`PluginHmrFacade`], read when no `hmr`
/// service is mounted.
pub const PLUGIN_HMR_SERVICE_KEY: &str = "pluginHmr";

/// HMR facade seam. The concrete native implementation is `dsh_boot_hmr::Hmr`;
/// this narrow interface lets production construction prove presence while test
/// or embedding owners supply the exact runtime they own.
#[async_trait]
pub trait PluginHmrFacade: Send + Sync {
    async fn reconcile_profile(
        &self,
        required: &[String],
    ) -> Result<(Vec<String>, Option<RestartReason>), String>;
}

#[async_trait]
impl PluginHmrFacade for dsh_boot_hmr::units::u100a::Hmr {
    async fn reconcile_profile(
        &self,
        required: &[String],
    ) -> Result<(Vec<String>, Option<RestartReason>), String> {
        let result = dsh_boot_hmr::units::u100a::Hmr::reconcile_profile(self, required)
            .await
            .map_err(|error| error.to_string())?;
        let restart = result
            .restart_reason
            .map(|reason| match reason {
                dsh_boot_hmr::units::u100a::RestartReason::PackageMoved => {
                    RestartReason::PackageMoved
                }
                dsh_boot_hmr::units::u100a::RestartReason::ModuleComparison => {
                    RestartReason::ModuleComparison
                }
            })
            .or_else(|| {
                result.pending.first().map(|pending| match pending.reason {
                    dsh_boot_hmr::units::u100a::PendingReason::HostModule => {
                        RestartReason::HostModule
                    }
                    dsh_boot_hmr::units::u100a::PendingReason::UnmanagedPlugin => {
                        RestartReason::UnmanagedPlugin
                    }
                    dsh_boot_hmr::units::u100a::PendingReason::ModuleComparison => {
                        RestartReason::ModuleComparison
                    }
                })
            });
        Ok((result.warnings, restart))
    }
}

/// Official catalog facade. Entries are value snapshots at construction time;
/// detail payloads stay in their owning files/CDN reads rather than being
/// eagerly copied into the manager.
pub trait OfficialCatalogFacade: Send + Sync {
    fn entries(&self) -> Vec<OfficialCatalogEntry>;
    fn optional_bundles(&self) -> BTreeSet<String>;
    fn protected_plugins(&self) -> BTreeSet<String>;
}

pub struct RustOfficialCatalog;

impl OfficialCatalogFacade for RustOfficialCatalog {
    fn entries(&self) -> Vec<OfficialCatalogEntry> {
        dsh_util_official_bundles::units::u072b::official_on_demand_catalog()
            .into_iter()
            .map(|entry| OfficialCatalogEntry {
                package_name: entry.package_name.to_owned(),
                meta: Some(serde_json::json!({
                    "title": entry.title,
                    "description": entry.description,
                    "icon": entry.icon,
                })),
                platforms: entry
                    .platforms
                    .map(|platforms| serde_json::json!(platforms)),
            })
            .collect()
    }

    fn optional_bundles(&self) -> BTreeSet<String> {
        // Oracle `optional` is strictly OPTIONAL_BUNDLES membership; on-demand
        // catalog bundles are offered through the catalog instead.
        dsh_util_official_bundles::units::u072b::OPTIONAL_BUNDLES
            .iter()
            .map(|name| (*name).to_owned())
            .collect()
    }

    fn protected_plugins(&self) -> BTreeSet<String> {
        dsh_util_official_bundles::units::u072b::PROTECTED_PLUGINS
            .iter()
            .map(|name| (*name).to_owned())
            .collect()
    }
}

/// Validated service configuration after oracle defaults are applied.
#[derive(Debug, Clone)]
pub struct PluginManagerServiceConfig {
    pub pnpm_command: String,
    pub output_bytes: usize,
    pub lock_wait_ms: u64,
    pub inspect_timeout_ms: u64,
    pub idle_timeout_ms: u64,
    pub git_transport_timeout_ms: u64,
    pub registry: RegistryValue,
    pub fallback_registries: Vec<String>,
    pub version_list_limit: usize,
    pub runtime_version: String,
}

impl Default for PluginManagerServiceConfig {
    fn default() -> Self {
        Self {
            pnpm_command: "pnpm".into(),
            output_bytes: 16_384,
            lock_wait_ms: 120_000,
            inspect_timeout_ms: 20_000,
            idle_timeout_ms: 600_000,
            git_transport_timeout_ms: 5_000,
            registry: None,
            fallback_registries: vec![NPMMIRROR_REGISTRY.into()],
            version_list_limit: 20,
            runtime_version: dsh_boot_app_boot::units::u093a::dsh_runtime_version(),
        }
    }
}

impl PluginManagerServiceConfig {
    pub fn from_value(value: &Value) -> Result<Self, String> {
        let mut config = Self::default();
        let Some(object) = value.as_object() else {
            if value.is_null() {
                return Ok(config);
            }
            return Err("plugin-manager config must be an object".into());
        };
        fn integer(
            object: &serde_json::Map<String, Value>,
            key: &str,
            target: &mut u64,
            minimum: u64,
        ) -> Result<(), String> {
            if let Some(value) = object.get(key) {
                let number = value
                    .as_u64()
                    .ok_or_else(|| format!("plugin-manager {key} must be an integer"))?;
                if number < minimum {
                    return Err(format!("plugin-manager {key} must be at least {minimum}"));
                }
                *target = number;
            }
            Ok(())
        }
        if let Some(value) = object.get("pnpmCommand") {
            config.pnpm_command = value
                .as_str()
                .filter(|value| !value.is_empty())
                .ok_or_else(|| "plugin-manager pnpmCommand must be a non-empty string".to_owned())?
                .to_owned();
        }
        integer(object, "lockWaitMs", &mut config.lock_wait_ms, 0)?;
        integer(
            object,
            "inspectTimeoutMs",
            &mut config.inspect_timeout_ms,
            1_000,
        )?;
        integer(object, "idleTimeoutMs", &mut config.idle_timeout_ms, 1_000)?;
        integer(
            object,
            "gitTransportTimeoutMs",
            &mut config.git_transport_timeout_ms,
            1_000,
        )?;
        let mut output = config.output_bytes as u64;
        integer(object, "outputBytes", &mut output, 1)?;
        config.output_bytes = usize::try_from(output)
            .map_err(|_| "plugin-manager outputBytes is too large".to_owned())?;
        let mut versions = config.version_list_limit as u64;
        integer(object, "versionListLimit", &mut versions, 1)?;
        config.version_list_limit = usize::try_from(versions)
            .map_err(|_| "plugin-manager versionListLimit is too large".to_owned())?;
        if let Some(value) = object.get("registry") {
            if value.is_null() {
                config.registry = None;
            } else {
                let url = value
                    .as_str()
                    .filter(|url| url.starts_with("http://") || url.starts_with("https://"))
                    .ok_or_else(|| "plugin-manager registry must be an http(s) URL".to_owned())?;
                config.registry = Some(normalize_registry(url)?);
            }
        }
        if let Some(value) = object.get("fallbackRegistries") {
            let rows = value
                .as_array()
                .ok_or_else(|| "plugin-manager fallbackRegistries must be an array".to_owned())?;
            config.fallback_registries = rows
                .iter()
                .map(|row| {
                    let url = row
                        .as_str()
                        .filter(|url| url.starts_with("http://") || url.starts_with("https://"))
                        .ok_or_else(|| {
                            "plugin-manager fallbackRegistries entries must be http(s) URLs"
                                .to_owned()
                        })?;
                    normalize_registry(url)
                })
                .collect::<Result<Vec<_>, String>>()?;
        }
        Ok(config)
    }

    /// Construct the immutable manager config from the authoritative profile
    /// context and facades. No mutable runtime state is copied into the config.
    pub fn manager_config(
        &self,
        profile: &PluginManagerProfileContext,
        hmr: bool,
        catalog: &dyn OfficialCatalogFacade,
    ) -> PluginManagerConfig {
        let mut config = PluginManagerConfig::new(
            profile.name.clone(),
            profile.dir.clone(),
            profile.install_anchor.clone(),
        );
        config.pnpm_command = self.pnpm_command.clone();
        config.output_bytes = self.output_bytes;
        config.lock_wait_ms = self.lock_wait_ms;
        config.inspect_timeout_ms = self.inspect_timeout_ms;
        config.idle_timeout_ms = self.idle_timeout_ms;
        config.git_transport_timeout_ms = self.git_transport_timeout_ms;
        config.registry = self.registry.clone();
        config.fallback_registries = self.fallback_registries.clone();
        config.version_list_limit = self.version_list_limit;
        config.runtime_version = self.runtime_version.clone();
        config.hmr = hmr;
        config.started_bundles = profile.started_bundles.clone();
        config.optional_bundles = catalog.optional_bundles();
        config.protected_plugins = catalog.protected_plugins();
        config.official_catalog = catalog.entries();
        config
    }
}

/// Production Cordis service plugin. It publishes the manager as
/// `pluginManager`, wires the event plane, refreshes inventory from the live
/// facade on every list call through a lightweight adapter, and owns disposal
/// of package-operation state through the manager value itself.
pub struct PluginManagerPlugin {
    config: PluginManagerServiceConfig,
    catalog: Arc<dyn OfficialCatalogFacade>,
}

impl PluginManagerPlugin {
    pub fn new(
        config: PluginManagerServiceConfig,
        catalog: Arc<dyn OfficialCatalogFacade>,
    ) -> Self {
        Self { config, catalog }
    }

    pub fn production(config: PluginManagerServiceConfig) -> Self {
        Self::new(config, Arc::new(RustOfficialCatalog))
    }
}

#[async_trait]
impl Plugin for PluginManagerPlugin {
    fn name(&self) -> &'static str {
        "plugin-manager"
    }

    async fn apply(&self, ctx: &CordisContext) -> dsh_prelude::anyhow::Result<()> {
        let profile = ctx
            .get::<JsServiceValue>(PROFILE_CONTEXT_SERVICE_KEY)
            .ok_or_else(|| {
                dsh_prelude::anyhow::anyhow!("plugin-manager requires the `profileContext` service")
            })?;
        let profile: PluginManagerProfileContext = serde_json::from_value(profile.0.clone())?;
        // A host without the Node HMR service may publish its own live profile
        // reload under [`PLUGIN_HMR_SERVICE_KEY`].
        let hmr: Option<Arc<dyn PluginHmrFacade>> = ctx
            .get::<dsh_boot_hmr::units::u100a::Hmr>(dsh_boot_hmr::units::u100a::HMR_SERVICE)
            .map(|hmr| hmr as Arc<dyn PluginHmrFacade>)
            .or_else(|| {
                ctx.get::<Arc<dyn PluginHmrFacade>>(PLUGIN_HMR_SERVICE_KEY)
                    .map(|hmr| (*hmr).clone())
            });
        let events: Arc<dyn PluginManagerEventSink> = ctx
            .get::<EventPlane>(EVENT_PLANE_SERVICE_KEY)
            .map(|plane| {
                Arc::new(CordisPluginManagerEvents::new(plane)) as Arc<dyn PluginManagerEventSink>
            })
            .unwrap_or_else(|| Arc::new(NullPluginManagerEvents));
        let mut manager = PluginManager::new(self.config.manager_config(
            &profile,
            hmr.is_some(),
            self.catalog.as_ref(),
        ))
        .with_events(events);
        if let Some(hmr) = hmr {
            manager = manager.with_hmr(hmr);
        }
        if let Some(loader) = ctx.get::<dsh_vendor_loader::units::u101b::LoaderService>("loader") {
            let packages =
                ctx.get::<dsh_boot_app_boot::units::u093d::PluginPackages>("pluginPackages");
            let parent_url = url::Url::from_file_path(profile.dir.join("package.json"))
                .ok()
                .map(|url| url.to_string());
            let inventory = Arc::new(LoaderPluginInventoryFacade {
                loader: (*loader).clone(),
                packages,
                parent_url,
                metadata: SharedMetadata::default(),
            });
            // The first window asks for the titles as soon as the plugins run:
            // read them while the plugins start.
            let early = inventory.clone();
            std::thread::spawn(move || early.metadata_of(&early.loader.entries()));
            manager = manager.with_inventory_facade(inventory);
        } else if let Some(inventory) = ctx.get::<Arc<dyn PluginInventoryFacade>>("pluginInventory")
        {
            manager = manager.with_inventory_facade(inventory.as_ref().clone());
        }
        let manager = Arc::new(manager);
        ctx.provide(PLUGIN_MANAGER_SERVICE_KEY, manager.clone())?;
        ctx.effect(move || async move {
            manager.stop_package_runs().await;
        })?;
        Ok(())
    }
}

/// Structured failure returned by the transport-neutral Remote namespace.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PluginManagerRemoteFailure {
    pub code: String,
    pub message: String,
    #[serde(default)]
    pub details: serde_json::Map<String, Value>,
}

impl PluginManagerRemoteFailure {
    pub fn invalid(method: &str, message: impl Into<String>) -> Self {
        Self {
            code: "plugin-manager/arguments-invalid".into(),
            message: format!("{method}: {}", message.into()),
            details: Default::default(),
        }
    }
    pub fn operation(method: &str, message: impl Into<String>) -> Self {
        Self {
            code: "plugin-manager/operation-error".into(),
            message: format!("{method}: {}", message.into()),
            details: Default::default(),
        }
    }
}

fn arg<'a>(
    args: &'a Value,
    method: &str,
    key: &str,
) -> Result<&'a Value, PluginManagerRemoteFailure> {
    args.get(key)
        .ok_or_else(|| PluginManagerRemoteFailure::invalid(method, format!("missing `{key}`")))
}
fn string_arg(args: &Value, method: &str, key: &str) -> Result<String, PluginManagerRemoteFailure> {
    arg(args, method, key)?
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| {
            PluginManagerRemoteFailure::invalid(method, format!("`{key}` must be a string"))
        })
}
fn bool_arg(args: &Value, method: &str, key: &str) -> Result<bool, PluginManagerRemoteFailure> {
    arg(args, method, key)?.as_bool().ok_or_else(|| {
        PluginManagerRemoteFailure::invalid(method, format!("`{key}` must be a boolean"))
    })
}
fn optional_object(args: &Value) -> Option<Value> {
    args.get("options")
        .cloned()
        .filter(|value| !value.is_null())
}
fn decode<T: for<'de> Deserialize<'de>>(
    value: Value,
    method: &str,
    key: &str,
) -> Result<T, PluginManagerRemoteFailure> {
    serde_json::from_value(value).map_err(|error| {
        PluginManagerRemoteFailure::invalid(method, format!("invalid `{key}`: {error}"))
    })
}

/// `options.names` of a `listBundles` call.
fn bundle_names(args: &Value, method: &str) -> Result<Option<BTreeSet<String>>, PluginManagerRemoteFailure> {
    match args.pointer("/options/names") {
        None | Some(Value::Null) => Ok(None),
        Some(names) => serde_json::from_value(names.clone())
            .map(Some)
            .map_err(|error| PluginManagerRemoteFailure::invalid(method, format!("options.names: {error}"))),
    }
}

/// Exact unary Remote namespace of the oracle service. This adapter is transport
/// neutral: Host gateway composition invokes it with the already decoded named
/// argument object, while tests can exercise every method without a web server.
pub struct PluginManagerRemoteNamespace {
    manager: Arc<PluginManager>,
}

impl PluginManagerRemoteNamespace {
    pub const METHODS: [&'static str; 15] = [
        "readBundleDetail",
        "listVersionExemptions",
        "setVersionExemption",
        "listPlugins",
        "listBundles",
        "registries",
        "inspect",
        "listVersions",
        "updateBundle",
        "setPluginEnabled",
        "setBundleEnabled",
        "installBundle",
        "waitForInstall",
        "cancelInstall",
        "removeBundle",
    ];

    pub fn new(manager: Arc<PluginManager>) -> Self {
        Self { manager }
    }

    pub async fn invoke(
        &self,
        method: &str,
        args: Value,
    ) -> Result<Value, PluginManagerRemoteFailure> {
        let manager = self.manager.clone();
        let value = match method {
            "readBundleDetail" => {
                let name = string_arg(&args, method, "name")?;
                let language = string_arg(&args, method, "language")?;
                serde_json::to_value(
                    manager
                        .read_bundle_detail(&name, &language)
                        .map_err(|e| PluginManagerRemoteFailure::operation(method, e))?,
                )
                .unwrap_or(Value::Null)
            }
            "listVersionExemptions" => manager.list_version_exemptions(),
            "setVersionExemption" => {
                let package = string_arg(&args, method, "packageVersion")?;
                let runtime = string_arg(&args, method, "runtimeVersion")?;
                let enabled = bool_arg(&args, method, "enabled")?;
                let accept = args.get("acceptRisk").and_then(Value::as_bool);
                serde_json::to_value(
                    manager
                        .set_version_exemption(&package, &runtime, enabled, accept)
                        .await
                        .map_err(|e| PluginManagerRemoteFailure::operation(method, e))?,
                )
                .unwrap_or(Value::Null)
            }
            "listPlugins" => serde_json::to_value(
                manager
                    .list_plugins()
                    .map_err(|e| PluginManagerRemoteFailure::operation(method, e))?,
            )
            .unwrap_or(Value::Null),
            "listBundles" => serde_json::to_value(
                manager
                    .list_bundles_named(bundle_names(&args, method)?.as_ref())
                    .map_err(|e| PluginManagerRemoteFailure::operation(method, e))?,
            )
            .unwrap_or(Value::Null),
            "registries" => serde_json::to_value(
                manager
                    .registries()
                    .await
                    .map_err(|e| PluginManagerRemoteFailure::operation(method, e))?,
            )
            .unwrap_or(Value::Null),
            "inspect" => {
                let spec = string_arg(&args, method, "spec")?;
                let options = optional_object(&args)
                    .map(|value| decode::<InspectOptions>(value, method, "options"))
                    .transpose()?;
                serde_json::to_value(manager.inspect(&spec, options).await).unwrap_or(Value::Null)
            }
            "listVersions" => {
                let name = string_arg(&args, method, "name")?;
                let options = optional_object(&args)
                    .map(|value| decode::<ListVersionsOptions>(value, method, "options"))
                    .transpose()?;
                serde_json::to_value(manager.list_versions(&name, options).await)
                    .unwrap_or(Value::Null)
            }
            "updateBundle" => {
                let name = string_arg(&args, method, "name")?;
                let version = string_arg(&args, method, "version")?;
                let options = optional_object(&args)
                    .map(|value| decode::<UpdateBundleOptions>(value, method, "options"))
                    .transpose()?;
                serde_json::to_value(manager.update_bundle(&name, &version, options).await)
                    .unwrap_or(Value::Null)
            }
            "setPluginEnabled" => {
                let id = string_arg(&args, method, "id")?;
                let enabled = bool_arg(&args, method, "enabled")?;
                serde_json::to_value(
                    manager
                        .set_plugin_enabled(&id, enabled)
                        .await
                        .map_err(|e| PluginManagerRemoteFailure::operation(method, e))?,
                )
                .unwrap_or(Value::Null)
            }
            "setBundleEnabled" => {
                let name = string_arg(&args, method, "name")?;
                let enabled = bool_arg(&args, method, "enabled")?;
                serde_json::to_value(
                    manager
                        .set_bundle_enabled(&name, enabled)
                        .await
                        .map_err(|e| PluginManagerRemoteFailure::operation(method, e))?,
                )
                .unwrap_or(Value::Null)
            }
            "installBundle" => {
                let spec = string_arg(&args, method, "spec")?;
                let options = optional_object(&args)
                    .map(|value| decode::<InstallBundleOptions>(value, method, "options"))
                    .transpose()?;
                serde_json::to_value(
                    manager
                        .install_bundle(&spec, options)
                        .await
                        .map_err(|e| PluginManagerRemoteFailure::operation(method, e))?,
                )
                .unwrap_or(Value::Null)
            }
            "waitForInstall" => {
                let id = string_arg(&args, method, "requestId")?;
                serde_json::to_value(manager.wait_for_install(&id).await).unwrap_or(Value::Null)
            }
            "cancelInstall" => {
                let id = string_arg(&args, method, "requestId")?;
                serde_json::to_value(manager.cancel_install(&id)).unwrap_or(Value::Null)
            }
            "removeBundle" => {
                let name = string_arg(&args, method, "name")?;
                serde_json::to_value(
                    manager
                        .remove_bundle(&name)
                        .await
                        .map_err(|e| PluginManagerRemoteFailure::operation(method, e))?,
                )
                .unwrap_or(Value::Null)
            }
            _ => {
                return Err(PluginManagerRemoteFailure {
                    code: "plugin-manager/method-unavailable".into(),
                    message: format!("no such pluginManager Remote method: {method}"),
                    details: Default::default(),
                });
            }
        };
        Ok(value)
    }
}

/// Startup provider for the oracle's data-only profile service. The launch
/// process owns discovery; this plugin only publishes the frozen facts.
pub struct PluginManagerProfileContextProvider {
    pub context: PluginManagerProfileContext,
}

#[async_trait]
impl Plugin for PluginManagerProfileContextProvider {
    fn name(&self) -> &'static str {
        "plugin-manager-profile-context"
    }

    async fn apply(&self, ctx: &CordisContext) -> dsh_prelude::anyhow::Result<()> {
        ctx.provide(
            PROFILE_CONTEXT_SERVICE_KEY,
            Arc::new(JsServiceValue(serde_json::to_value(&self.context)?)),
        )?;
        Ok(())
    }
}

/// Native Loader factory for `@deepseek-ai/dsh-plugin-manager`.
pub struct PluginManagerNativeFactory {
    required: Vec<String>,
}

impl Default for PluginManagerNativeFactory {
    fn default() -> Self {
        Self {
            required: vec!["profileContext".into()],
        }
    }
}

impl dsh_vendor_loader::units::u101b::NativeFactory for PluginManagerNativeFactory {
    fn required_services(&self) -> &[String] {
        &self.required
    }

    fn create(&self, config: Value) -> dsh_prelude::anyhow::Result<Arc<dyn Plugin>> {
        let config = PluginManagerServiceConfig::from_value(&config)
            .map_err(|message| dsh_prelude::anyhow::anyhow!(message))?;
        Ok(Arc::new(PluginManagerPlugin::production(config)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (tempfile::TempDir, PluginManagerConfig) {
        let root = tempfile::tempdir().expect("temporary profile");
        let profile = root.path().join("profile");
        fs::create_dir_all(&profile).expect("profile directory");
        fs::write(
            profile.join("package.json"),
            r#"{"name":"test-profile","dsh":{"profile":{"bundles":[]}}}"#,
        )
        .expect("profile manifest");
        fs::write(
            profile.join(PATCH_FILENAME),
            "- insert:\n  - id: row\n    name: module\n",
        )
        .expect("profile patch");
        let anchor = root.path().join("installation.json");
        fs::write(&anchor, r#"{"name":"installation","dependencies":{}}"#)
            .expect("installation anchor");
        let config = PluginManagerConfig::new("test", profile, anchor);
        (root, config)
    }

    fn write_bundle(root: &tempfile::TempDir, name: &str) {
        let package = root.path().join("node_modules").join(name);
        fs::create_dir_all(&package).expect("bundle directory");
        fs::write(
            package.join("package.json"),
            format!(
                r#"{{"name":"{name}","version":"0.1.0","dsh":{{"bundle":{{"patch":"cordis.yml"}}}}}}"#
            ),
        )
        .expect("bundle manifest");
        fs::write(
            package.join("cordis.yml"),
            "- insert:\n  - id: bundle-row\n    name: bundle-module\n",
        )
        .expect("bundle patch");
    }

    fn write_profile_payload(root: &tempfile::TempDir, name: &str) {
        let source = root.path().join("node_modules").join(name);
        let target = root.path().join("profile").join("node_modules").join(name);
        fs::create_dir_all(&target).expect("profile bundle directory");
        for file in ["package.json", "cordis.yml"] {
            fs::copy(source.join(file), target.join(file)).expect("copy profile bundle payload");
        }
    }

    #[test]
    fn bundle_detail_uses_locale_document_and_relative_image() {
        struct NoInventory;
        impl PluginInventoryFacade for NoInventory {
            fn plugin_inventory(&self) -> Vec<PluginInfo> {
                panic!("a detail read must not project live plugin rows");
            }
        }

        let (root, config) = fixture();
        let name = "documented";
        write_bundle(&root, name);
        select_bundle(&root, name, false);
        let package = root.path().join("node_modules").join(name);
        fs::create_dir(package.join("locale")).unwrap();
        fs::create_dir(package.join("docs")).unwrap();
        fs::write(
            package.join("locale/en.json"),
            r#"{"meta":{"detail":"docs/DETAIL.md"}}"#,
        )
        .unwrap();
        fs::write(package.join("docs/DETAIL.md"), "![Preview](preview.svg)").unwrap();
        fs::write(package.join("docs/preview.svg"), "<svg/>").unwrap();
        let manager = PluginManager::new(config).with_inventory_facade(Arc::new(NoInventory));
        assert_eq!(
            manager.read_bundle_detail(name, "en-US").unwrap(),
            BundleDetail::Found {
                origin: BundleDetailOrigin::Locale,
                path: "docs/DETAIL.md".into(),
                markdown: "![Preview](preview.svg)".into(),
            }
        );
        let image = manager
            .read_bundle_detail_image(name, "docs/DETAIL.md", "preview.svg")
            .unwrap()
            .unwrap();
        assert_eq!(image.media_type, "image/svg+xml");
        assert_eq!(image.body, b"<svg/>");
        assert!(
            manager
                .read_bundle_detail_image(name, "docs/DETAIL.md", "../../preview.svg")
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn bundle_detail_only_reads_packages_listed_as_locally_available() {
        let (root, mut config) = fixture();
        let anchor = &config.install_anchor;
        fs::write(anchor, r#"{"dependencies":{"shipped":"1","plain":"1"}}"#).unwrap();
        write_bundle(&root, "shipped");
        write_bundle(&root, "unlisted");
        write_bundle(&root, "offered");
        config.official_catalog.push(OfficialCatalogEntry {
            package_name: "offered".into(),
            meta: None,
            platforms: None,
        });
        let plain = root.path().join("node_modules/plain");
        fs::create_dir(&plain).unwrap();
        fs::write(plain.join("package.json"), r#"{"name":"plain"}"#).unwrap();
        let manager = PluginManager::new(config);
        assert!(manager.local_detail_dir("shipped").unwrap().is_some());
        assert!(manager.local_detail_dir("offered").unwrap().is_none());
        assert!(manager.local_detail_dir("plain").is_err());
        assert!(manager.local_detail_dir("unlisted").is_err());
    }

    #[test]
    fn platform_errors_preserve_order_and_distinguish_malformed_metadata() {
        let host = crate::units::u094c::run_tree::node_platform();
        assert!(platform_error(Some(&serde_json::json!([host]))).is_none());
        let names = if host == "darwin" { ["linux", "freebsd"] } else { ["darwin", "win32"] };
        let error = platform_error(Some(&serde_json::json!(names))).unwrap();
        assert_eq!(serde_json::to_value(error).unwrap(), serde_json::json!({
            "code": "unsupported-platform", "platforms": names
        }));
        let malformed = platform_error(Some(&serde_json::json!(["bogus"]))).unwrap();
        assert_eq!(malformed.code, ManagementErrorCode::OperationError);
        assert!(malformed.platforms.is_none());
    }

    #[test]
    fn shipped_bundle_lists_package_owned_display_metadata() {
        let (root, config) = fixture();
        let name = "@example/metadata-bundle";
        write_bundle(&root, name);
        let package = root.path().join("node_modules").join(name);
        fs::write(
            package.join("package.json"),
            serde_json::json!({
                "name": name,
                "version": "0.1.0",
                "exports": {
                    "./package.json": "./package.json",
                    "./locale/*.json": "./locale/*.json"
                },
                "icon": "./icon.svg",
                "dsh": {"bundle": {"patch": "cordis.yml"}}
            })
            .to_string(),
        )
        .unwrap();
        fs::create_dir(package.join("locale")).unwrap();
        fs::write(
            package.join("locale/en.json"),
            r#"{"meta":{"title":"Fixture bundle","description":"Fixture description"}}"#,
        )
        .unwrap();
        fs::write(
            package.join("icon.svg"),
            r#"<svg xmlns="http://www.w3.org/2000/svg"/>"#,
        )
        .unwrap();
        fs::write(
            &config.install_anchor,
            format!(r#"{{"name":"installation","dependencies":{{"{name}":"0.1.0"}}}}"#),
        )
        .unwrap();

        let manager = PluginManager::new(config);
        let rows = manager.list_bundles().unwrap();
        let named = manager.list_bundles_named(Some(&BTreeSet::from([name.to_owned(), "unknown".to_owned()]))).unwrap();
        assert_eq!(serde_json::to_value(named).unwrap(), serde_json::json!([rows.iter().find(|row| row.name == name).unwrap()]));
        let meta = rows
            .iter()
            .find(|row| row.name == name)
            .unwrap()
            .meta
            .as_ref()
            .unwrap();
        assert_eq!(meta["title"]["en"], "Fixture bundle");
        assert_eq!(meta["description"]["en"], "Fixture description");
        assert!(
            meta["icon"]
                .as_str()
                .unwrap()
                .starts_with("data:image/svg+xml;base64,")
        );
    }

    #[tokio::test]
    async fn shipped_official_optional_bundle_can_be_enabled_without_installing() {
        let (root, mut config) = fixture();
        let name = "@deepseek-ai/dsh-experimental-voice-input-bundle";
        write_bundle(&root, name);
        fs::write(
            &config.install_anchor,
            serde_json::json!({"dependencies": { (name): "0.1.0" }}).to_string(),
        )
        .unwrap();
        config.optional_bundles = RustOfficialCatalog.optional_bundles();
        let manager = PluginManager::new(config);
        let row = manager
            .list_bundles()
            .unwrap()
            .into_iter()
            .find(|row| row.name == name)
            .unwrap();
        assert!(row.official && row.optional && !row.installed && !row.enabled);
        assert_eq!(row.availability, BundleAvailability::Installation);
        manager.set_bundle_enabled(name, true).await.unwrap();
        let row = manager
            .list_bundles()
            .unwrap()
            .into_iter()
            .find(|row| row.name == name)
            .unwrap();
        assert!(row.enabled && !row.installed);
    }

    fn select_bundle(root: &tempfile::TempDir, name: &str, installed: bool) {
        let path = root.path().join("profile").join("package.json");
        let mut manifest: Value =
            serde_json::from_str(&fs::read_to_string(&path).expect("profile manifest text"))
                .expect("profile manifest json");
        if installed {
            if manifest.get("dependencies").is_none() {
                manifest["dependencies"] = Value::Object(Default::default());
            }
            manifest["dependencies"][name] = Value::String("0.1.0".into());
        }
        manifest["dsh"]["profile"]["bundles"] = Value::Array(vec![Value::String(name.into())]);
        fs::write(
            path,
            serde_json::to_string(&manifest).expect("profile manifest serialization"),
        )
        .expect("write selected profile manifest");
    }

    #[cfg(unix)]
    fn write_remove_pnpm(root: &tempfile::TempDir) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;

        let script = root.path().join("fake-pnpm");
        let root_literal =
            serde_json::to_string(&root.path().display().to_string()).expect("root path json");
        fs::write(
            &script,
            format!(
                r#"#!/usr/bin/env python3
import json
import os
import shutil
import sys

if len(sys.argv) < 3 or sys.argv[1] != "remove":
    sys.exit(2)
name = sys.argv[2]
with open("package.json", encoding="utf-8") as source:
    manifest = json.load(source)
for section in ("dependencies", "devDependencies", "peerDependencies", "optionalDependencies"):
    if isinstance(manifest.get(section), dict):
        manifest[section].pop(name, None)
with open("package.json", "w", encoding="utf-8") as target:
    json.dump(manifest, target)
shutil.rmtree(os.path.join({root_literal}, "profile", "node_modules", name), ignore_errors=True)
print("removed")
"#,
            ),
        )
        .expect("fake pnpm");
        let mut permissions = fs::metadata(&script)
            .expect("fake pnpm metadata")
            .permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(&script, permissions).expect("fake pnpm executable");
        script
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn install_rolls_back_a_bundle_whose_patch_cannot_be_read_and_streams_its_log() {
        use std::os::unix::fs::PermissionsExt;

        struct Recording(Mutex<Vec<(&'static str, Value)>>);
        impl PluginManagerEventSink for Recording {
            fn emit(&self, event: &'static str, payload: Value) {
                self.0.lock().expect("events").push((event, payload));
            }
        }

        let (root, mut config) = fixture();
        let script = root.path().join("fake-pnpm");
        fs::write(
            &script,
            r#"#!/usr/bin/env python3
import json, os, sys
if sys.argv[1] != "add":
    sys.exit(2)
name = "dsh-plugin-bad"
with open("package.json", encoding="utf-8") as source:
    manifest = json.load(source)
manifest.setdefault("dependencies", {})[name] = "0.1.0"
with open("package.json", "w", encoding="utf-8") as target:
    json.dump(manifest, target)
package = os.path.join("node_modules", name)
os.makedirs(package, exist_ok=True)
with open(os.path.join(package, "package.json"), "w", encoding="utf-8") as target:
    json.dump({"name": name, "version": "0.1.0", "dsh": {"bundle": {"patch": "./cordis.patch.yml"}}}, target)
with open(os.path.join(package, "cordis.patch.yml"), "w", encoding="utf-8") as target:
    target.write("plugins: {}\n")
print("added dsh-plugin-bad")
"#,
        )
        .expect("fake pnpm");
        let mut permissions = fs::metadata(&script).expect("metadata").permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(&script, permissions).expect("executable");
        config.pnpm_command = script.display().to_string();
        let profile = config.profile_dir.clone();
        let before = fs::read_to_string(profile.join("package.json")).expect("manifest");
        let events = Arc::new(Recording(Mutex::new(Vec::new())));
        let manager = PluginManager::new(config).with_events(events.clone());

        let result = manager
            .install_bundle(
                "dsh-plugin-bad",
                Some(InstallBundleOptions {
                    request_id: Some("request".into()),
                    ..InstallBundleOptions::default()
                }),
            )
            .await
            .expect("install result");

        assert_eq!(result.application, ChangeApplication::Failed);
        let output = &result
            .package_result
            .as_ref()
            .expect("package result")
            .output;
        assert!(
            output.contains("Cannot validate installed package dsh-plugin-bad: Error:"),
            "{output}"
        );
        assert_eq!(
            fs::read_to_string(profile.join("package.json")).expect("manifest"),
            before
        );
        let logs: Vec<Value> = events
            .0
            .lock()
            .expect("events")
            .iter()
            .filter(|(event, _)| *event == PLUGIN_MANAGER_INSTALL_LOG_EVENT)
            .map(|(_, payload)| payload.clone())
            .collect();
        assert!(logs.iter().all(|chunk| chunk["requestId"] == "request"));
        assert!(logs.iter().any(|chunk| {
            chunk["text"]
                .as_str()
                .is_some_and(|text| text.contains("added dsh-plugin-bad"))
        }));
        assert!(
            logs.last()
                .expect("closing chunk")
                .get("exitCode")
                .is_some()
        );
    }

    #[test]
    fn registry_for_prefers_the_request_then_the_install_registry() {
        let (_root, config) = fixture();
        let manager = PluginManager::new(config);
        assert_eq!(manager.registry_for("pkg", None), None);
        manager
            .installed_from
            .lock()
            .expect("installed from")
            .insert("pkg".into(), Some("http://local/".into()));
        assert_eq!(
            manager.registry_for("pkg", None),
            Some(Some("http://local/".into()))
        );
        assert_eq!(manager.registry_for("pkg", Some(None)), Some(None));
    }

    fn recording_hmr(restart: bool) -> Arc<RecordingHmr> {
        Arc::new(RecordingHmr {
            calls: Mutex::new(Vec::new()),
            restart,
        })
    }

    fn plugin_info() -> PluginInfo {
        PluginInfo {
            entry_id: "row".into(),
            module_name: "module".into(),
            meta: None,
            enabled: true,
            fiber_phase: Some(PluginFiberPhase::Active),
            diagnostic: None,
            patch_id: None,
            read_only_reason: None,
        }
    }

    struct DynamicInventory(Mutex<Vec<PluginInfo>>);

    impl PluginInventoryFacade for DynamicInventory {
        fn plugin_inventory(&self) -> Vec<PluginInfo> {
            self.0.lock().expect("inventory").clone()
        }
    }

    struct RecordingHmr {
        calls: Mutex<Vec<Vec<String>>>,
        restart: bool,
    }

    #[dsh_prelude::async_trait]
    impl PluginHmrFacade for RecordingHmr {
        async fn reconcile_profile(
            &self,
            required: &[String],
        ) -> Result<(Vec<String>, Option<RestartReason>), String> {
            self.calls
                .lock()
                .expect("hmr calls")
                .push(required.to_vec());
            Ok((
                Vec::new(),
                self.restart.then_some(RestartReason::ModuleComparison),
            ))
        }
    }

    #[test]
    fn listings_made_together_share_one_read_of_the_titles() {
        let reads = Mutex::new(Vec::new());
        let shared = SharedMetadata::default();
        let read = |name: &str| {
            reads.lock().unwrap().push(name.to_owned());
            (name != "plain").then(|| Value::from(format!("about {name}")))
        };
        let start = std::time::Instant::now();
        let about = |name: &str| Some(Value::from(format!("about {name}")));
        assert_eq!(shared.of(["a", "plain", "a"].into_iter(), start, read), [about("a"), None, about("a")]);
        assert_eq!(shared.of(["plain", "new"].into_iter(), start + METADATA_SHARED_FOR, read), [None, about("new")]);
        assert_eq!(*reads.lock().unwrap(), ["a", "plain", "new"]);

        shared.forget();
        shared.of(["a"].into_iter(), start, read);
        assert_eq!(reads.lock().unwrap().len(), 4, "a changed plugin is read again");
        shared.of(["a"].into_iter(), start + METADATA_SHARED_FOR * 2, read);
        assert_eq!(reads.lock().unwrap().len(), 5, "an old title is read again");
    }

    #[test]
    fn a_change_of_the_plugins_forgets_their_titles_before_it_is_told() {
        #[derive(Default)]
        struct Titles(Mutex<usize>);
        impl PluginInventoryFacade for Titles {
            fn plugin_inventory(&self) -> Vec<PluginInfo> {
                Vec::new()
            }
            fn forget_metadata(&self) {
                *self.0.lock().unwrap() += 1;
            }
        }
        let (_root, config) = fixture();
        let titles = Arc::new(Titles::default());
        let manager = PluginManager::new(config).with_inventory_facade(titles.clone());
        manager.emit_event("plugin-manager/install-log", Value::Null);
        assert_eq!(*titles.0.lock().unwrap(), 0);
        manager.emit_event(PLUGIN_MANAGER_CHANGED_EVENT, Value::Null);
        assert_eq!(*titles.0.lock().unwrap(), 1);
    }

    #[test]
    fn inventory_facade_is_read_on_every_list() {
        let (_root, config) = fixture();
        let inventory = Arc::new(DynamicInventory(Mutex::new(vec![plugin_info()])));
        let manager = PluginManager::new(config).with_inventory_facade(inventory.clone());

        let first = manager.list_plugins().expect("first inventory");
        assert_eq!(first[0].fiber_phase, Some(PluginFiberPhase::Active));
        assert_eq!(first[0].patch_id.as_deref(), Some("row"));

        inventory.0.lock().expect("inventory")[0].fiber_phase = None;
        inventory.0.lock().expect("inventory")[0].enabled = false;
        let second = manager.list_plugins().expect("second inventory");
        assert_eq!(second[0].fiber_phase, None);
        assert!(!second[0].enabled);
    }

    #[test]
    fn the_plugin_index_has_the_packages_a_bundle_names_in_its_rows() {
        let (root, config) = fixture();
        let profile = config.profile_dir.clone();
        let modules = profile.join("node_modules");
        // As pnpm lays it out: a link in the profile, and what the bundle
        // depends on beside its real folder.
        let store = root.path().join("store/node_modules");
        let write = |dir: &Path, manifest: Value, client: &str| {
            fs::create_dir_all(dir).unwrap();
            fs::write(dir.join("package.json"), manifest.to_string()).unwrap();
            fs::write(dir.join("client.js"), client).unwrap();
            fs::write(dir.join("index.js"), "").unwrap();
        };
        let part = |name: &str| {
            serde_json::json!({
                "name": name, "version": "1.0.0", "exports": {".": "./index.js", "./client": "./client.js"},
                "dsh": {"client": {"platform": "web"}}
            })
        };
        let draws = |slot: &str| format!("ctx.get('slots').register({{ name: '{slot}', id: 'mine', component: C }})");
        let bundle = serde_json::json!({"name": "outer", "version": "1.0.0", "dsh": {"bundle": {"patch": "cordis.yml"}}});
        write(&store.join("outer"), bundle.clone(), "");
        fs::write(
            store.join("outer/cordis.yml"),
            "- insert:\n  - id: a\n    name: outer\n  - id: b\n    name: '@x/inner/host'\n  - id: c\n    name: ./packages/own/index.js\n  - id: d\n    name: also-direct\n  - id: e\n    name: '@deepseek-ai/dsh-tools'\n",
        )
        .unwrap();
        write(&store.join("@x/inner"), part("@x/inner"), &draws("settings.section"));
        write(&store.join("outer/packages/own"), part("own-part"), &draws("tool.call.toolview"));
        write(&store.join("@deepseek-ai/dsh-tools"), part("@deepseek-ai/dsh-tools"), "");
        fs::create_dir_all(&modules).unwrap();
        std::os::unix::fs::symlink(store.join("outer"), modules.join("outer")).unwrap();
        write(&modules.join("also-direct"), part("also-direct"), "");
        let manifest = |bundles: &str| {
            format!(r#"{{"name":"test-profile","dependencies":{{"outer":"1","also-direct":"1"}},"dsh":{{"profile":{{"bundles":{bundles}}}}}}}"#)
        };
        fs::write(profile.join("package.json"), manifest(r#"["outer"]"#)).unwrap();

        let manager = PluginManager::new(config);
        let index = manager.refresh_tier_index().unwrap();
        let listed: Vec<_> =
            index.plugins.iter().map(|(name, plugin)| (name.as_str(), plugin.enabled, plugin.part_of.join(" "))).collect();
        assert_eq!(
            listed,
            [
                ("@x/inner", true, "outer".to_owned()),
                ("also-direct", false, String::new()),
                ("outer", true, String::new()),
                ("own-part", true, "outer".to_owned()),
            ]
        );
        assert_eq!(index.indexes.slot_id["settings.section"], ["@x/inner"]);
        assert_eq!(index.indexes.slot_id["tool.call.toolview"], ["own-part"]);

        fs::write(profile.join("package.json"), manifest("[]")).unwrap();
        let off = manager.refresh_tier_index().unwrap();
        assert!(off.plugins.values().all(|plugin| !plugin.enabled), "a part goes with its bundle");
    }

    #[test]
    fn bundle_listing_reads_the_inventory_once() {
        struct CountingInventory(Mutex<usize>);
        impl PluginInventoryFacade for CountingInventory {
            fn plugin_inventory(&self) -> Vec<PluginInfo> {
                *self.0.lock().expect("count") += 1;
                vec![plugin_info()]
            }
        }

        let (root, config) = fixture();
        fs::write(
            &config.install_anchor,
            r#"{"dependencies":{"first":"1","second":"1","third":"1"}}"#,
        )
        .unwrap();
        for name in ["first", "second", "third"] {
            write_bundle(&root, name);
        }
        let inventory = Arc::new(CountingInventory(Mutex::new(0)));
        let manager = PluginManager::new(config).with_inventory_facade(inventory.clone());
        let bundles = manager.list_bundles().expect("bundles");
        assert_eq!(
            bundles
                .iter()
                .filter(|bundle| !bundle.rows.is_empty())
                .count(),
            3
        );
        assert_eq!(*inventory.0.lock().expect("count"), 1);
    }

    // ---- Oracle-parity tests: install lifecycle (items 1-3) ----

    fn write_executable(root: &tempfile::TempDir, name: &str, body: &str) -> std::path::PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let script = root.path().join(name);
        fs::write(&script, body).expect("script");
        let mut permissions = fs::metadata(&script).expect("metadata").permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(&script, permissions).expect("executable");
        script
    }

    const NOOP_PNPM: &str = "#!/usr/bin/env python3\nimport sys\nsys.exit(0)\n";

    #[dsh_prelude::tokio::test]
    async fn hmr_reinstall_is_refused_before_pnpm_runs() {
        let (root, mut config) = fixture();
        config.hmr = true;
        let script = write_executable(
            &root,
            "pnpm-refused",
            "#!/usr/bin/env python3\nimport sys\nsys.exit(3)\n",
        );
        config.pnpm_command = script.display().to_string();
        let profile = config.profile_dir.clone();
        fs::write(
            profile.join("package.json"),
            r#"{"name":"test-profile","dependencies":{"extra":"1.0.0"},"dsh":{"profile":{"bundles":[]}}}"#,
        )
        .unwrap();
        let manager = PluginManager::new(config);
        for spec in ["extra", "extra@2", "extra@^1.0.0"] {
            let result = manager.install_bundle(spec, None).await.expect("result");
            assert_eq!(result.application, ChangeApplication::Failed, "{spec}");
            assert_eq!(
                result.error.as_ref().expect("error").code,
                ManagementErrorCode::AlreadyInstalled,
                "{spec}"
            );
            assert!(!result.changed, "{spec}");
        }
        // A local directory whose manifest names the installed package is the same install.
        let local = root.path().join("local-extra");
        fs::create_dir_all(&local).unwrap();
        fs::write(
            local.join("package.json"),
            r#"{"name":"extra","version":"2.0.0"}"#,
        )
        .unwrap();
        let result = manager
            .install_bundle(&format!("link:{}", local.display()), None)
            .await
            .unwrap();
        assert_eq!(
            result.error.expect("error").code,
            ManagementErrorCode::AlreadyInstalled
        );
        // The SSH form of a saved git dependency matches its HTTP(S) spec.
        fs::write(
            profile.join("package.json"),
            r#"{"name":"test-profile","dependencies":{"saved":"git+ssh://git@git.example/team/sub/plugin.git#v1"},"dsh":{"profile":{"bundles":[]}}}"#,
        )
        .unwrap();
        let result = manager
            .install_bundle("git+https://git.example/team/sub/plugin.git#v1", None)
            .await
            .unwrap();
        assert_eq!(
            result.error.expect("error").code,
            ManagementErrorCode::AlreadyInstalled
        );
        // The refusal happens before approvals or pnpm write anything.
        assert!(!profile.join("pnpm-workspace.yaml").exists());
    }

    #[dsh_prelude::tokio::test]
    async fn successful_run_without_dependency_change_is_ambiguous_and_restored() {
        let (root, mut config) = fixture();
        let profile = config.profile_dir.clone();
        let original = r#"{"name":"test-profile","dependencies":{"extra":"1.0.0"},"dsh":{"profile":{"bundles":[]}}}"#;
        fs::write(profile.join("package.json"), original).unwrap();
        let script = write_executable(&root, "pnpm-noop", NOOP_PNPM);
        config.pnpm_command = script.display().to_string();
        let manager = PluginManager::new(config);
        let result = manager
            .install_bundle("extra-long@1", None)
            .await
            .expect("result");
        assert_eq!(result.application, ChangeApplication::Failed);
        assert_eq!(
            result.error.as_ref().expect("error").code,
            ManagementErrorCode::AmbiguousInstall
        );
        assert!(!result.changed);
        assert_eq!(
            fs::read_to_string(profile.join("package.json")).expect("manifest"),
            original
        );
    }

    #[dsh_prelude::tokio::test]
    async fn run_that_drops_dependencies_is_ambiguous_and_restores_them() {
        let (root, mut config) = fixture();
        let profile = config.profile_dir.clone();
        let original = r#"{"name":"test-profile","dependencies":{"extra":"1.0.0"},"dsh":{"profile":{"bundles":[]}}}"#;
        fs::write(profile.join("package.json"), original).unwrap();
        let script = write_executable(
            &root,
            "pnpm-destructive",
            "#!/usr/bin/env python3\nwith open('package.json', 'w') as target:\n    target.write('{}')\n",
        );
        config.pnpm_command = script.display().to_string();
        let manager = PluginManager::new(config);
        let result = manager
            .install_bundle("unknown", None)
            .await
            .expect("result");
        assert_eq!(
            result.error.as_ref().expect("error").code,
            ManagementErrorCode::AmbiguousInstall
        );
        // The original dependencies are restored after the ambiguous answer.
        assert_eq!(
            fs::read_to_string(profile.join("package.json")).expect("manifest"),
            original
        );
    }

    #[dsh_prelude::tokio::test]
    async fn repeated_installation_without_hmr_uses_the_saved_dependency() {
        let (root, mut config) = fixture();
        config.hmr = false;
        let profile = config.profile_dir.clone();
        // The saved dependency names the local directory's package.
        let local = root.path().join("plugins").join("extra");
        fs::create_dir_all(&local).unwrap();
        fs::write(
            local.join("package.json"),
            r#"{"name":"extra","version":"1.0.0"}"#,
        )
        .unwrap();
        let recorded = format!("link:{}", local.display());
        fs::write(
            profile.join("package.json"),
            format!(
                r#"{{"name":"test-profile","dependencies":{{"extra":"{recorded}"}},"dsh":{{"profile":{{"bundles":[]}}}}}}"#
            ),
        )
        .unwrap();
        // The installed payload is a valid bundle.
        write_bundle(&root, "extra");
        write_profile_payload(&root, "extra");
        let script = write_executable(&root, "pnpm-noop", NOOP_PNPM);
        config.pnpm_command = script.display().to_string();
        let manager = PluginManager::new(config);
        let result = manager
            .install_bundle(
                &format!("link:{}", local.display()),
                Some(InstallBundleOptions {
                    enabled: Some(false),
                    ..InstallBundleOptions::default()
                }),
            )
            .await
            .expect("result");
        assert_eq!(
            result.application,
            ChangeApplication::RestartRequired,
            "{result:?}"
        );
        assert_eq!(result.bundle.as_deref(), Some("extra"));
        assert!(!result.changed);
    }

    #[dsh_prelude::tokio::test]
    async fn implicit_registry_falls_back_only_when_the_default_is_public() {
        let (root, mut config) = fixture();
        let profile = config.profile_dir.clone();
        let pnpm = write_executable(&root, "pnpm-registry-fixture", r#"#!/bin/sh
if [ "$1" = config ]; then
    case "$3" in
        '@private:registry') echo 'https://private.invalid/';;
        '@public:registry') echo undefined;;
        registry) /bin/cat registry-fixture;;
        *) exit 1;;
    esac
    exit
fi
for arg in "$@"; do
    if [ "$arg" = '--registry=https://registry.npmmirror.com/' ] && [ "$1" = view ]; then
        printf '%s\n' '{"name":"example","version":"2.0.0","dsh":{"bundle":{"patch":"cordis.yml"}}}'
        exit 0
    fi
done
printf '%s\n' 'pnpm ERR_PNPM_META_FETCH_FAIL ENOTFOUND registry.npmjs.org' >&2
exit 1
"#);
        config.pnpm_command = pnpm.display().to_string();
        let manager = PluginManager::new(config);
        for (package, configured, falls_back) in [
            ("example", "https://registry.npmjs.org/", true),
            ("@public/example", "https://registry.npmjs.org/", true),
            ("@private/example", "https://registry.npmjs.org/", false),
            ("example", "https://private.invalid/", false),
            ("example", "undefined", false),
        ] {
            fs::write(profile.join("registry-fixture"), configured).unwrap();
            let expected = if falls_back {
                vec![None, Some("https://registry.npmmirror.com/".to_owned())]
            } else {
                vec![None]
            };
            match manager.inspect(package, None).await {
                PluginSpecInspection::Accepted { registry, .. } if falls_back => {
                    assert_eq!(registry, expected[1]);
                }
                PluginSpecInspection::Refused { registries, .. } if !falls_back => {
                    assert_eq!(registries.as_ref(), Some(&expected));
                }
                other => panic!("unexpected inspection for {package} at {configured}: {other:?}"),
            }
            let installed = manager.install_bundle(package, None).await.unwrap();
            assert_eq!(installed.registries.as_ref(), Some(&expected), "{package} at {configured}");
        }
    }

    #[dsh_prelude::tokio::test]
    async fn failed_run_restores_manifest_and_lockfile_across_registry_attempts() {
        let (root, mut config) = fixture();
        // Two public registries answer in order, so the run happens twice.
        config.registry = Some("https://registry.npmjs.org/".into());
        config.fallback_registries = vec!["https://registry.npmmirror.com".into()];
        let profile = config.profile_dir.clone();
        let original = r#"{"name":"test-profile","dependencies":{"extra":"1.0.0"},"dsh":{"profile":{"bundles":[]}}}"#;
        fs::write(profile.join("package.json"), original).unwrap();
        let script = write_executable(
            &root,
            "pnpm-network",
            "#!/usr/bin/env python3\nimport json, os, sys\nmanifest = {}\nif os.path.exists('package.json'):\n    with open('package.json') as source: manifest = json.load(source)\nmanifest.setdefault('dependencies', {})['network-gone'] = '1.0.0'\nwith open('package.json', 'w') as target: json.dump(manifest, target)\nwith open('pnpm-lock.yaml', 'w') as target: target.write('lockfileVersion: 99\\n')\nprint('pnpm ERR_PNPM_META_FETCH_FAIL ENOTFOUND registry.npmjs.org')\nsys.exit(42)\n",
        );
        config.pnpm_command = script.display().to_string();
        let manager = PluginManager::new(config);
        let result = manager
            .install_bundle("network-gone@1", None)
            .await
            .expect("result");
        assert_eq!(result.application, ChangeApplication::Failed);
        assert_eq!(
            result.error.as_ref().expect("error").code,
            ManagementErrorCode::OperationError
        );
        assert!(
            result
                .error
                .as_ref()
                .unwrap()
                .diagnostic
                .as_deref()
                .unwrap_or("")
                .contains("ENOTFOUND"),
            "{:?}",
            result.error
        );
        let package = result.package_result.as_ref().expect("package result");
        assert_eq!(package.kind, Some(PluginInstallFailureKind::Network));
        assert_eq!(
            result.registries.as_deref(),
            Some(
                &[
                    Some("https://registry.npmjs.org/".into()),
                    Some("https://registry.npmmirror.com/".into())
                ][..]
            ),
            "{:?}",
            result.registries
        );
        assert_eq!(result.failed_at, Some(FailureLocation::Registry));
        // Both the pre-existing manifest and the absent lockfile are as they were.
        assert_eq!(
            fs::read_to_string(profile.join("package.json")).expect("manifest"),
            original
        );
        assert!(
            !profile.join("pnpm-lock.yaml").exists(),
            "lockfile created by the failed run must be removed"
        );
        assert!(!result.changed);
    }

    #[dsh_prelude::tokio::test]
    async fn preexisting_lockfile_bytes_survive_a_failed_run() {
        let (root, mut config) = fixture();
        let profile = config.profile_dir.clone();
        fs::write(
            profile.join("package.json"),
            r#"{"name":"test-profile","dependencies":{},"dsh":{"profile":{"bundles":[]}}}"#,
        )
        .unwrap();
        let lockfile = "lockfileVersion: '6.0'\noriginal: true\n";
        fs::write(profile.join("pnpm-lock.yaml"), lockfile).unwrap();
        let script = write_executable(
            &root,
            "pnpm-network",
            "#!/usr/bin/env python3\nimport sys\nwith open('pnpm-lock.yaml', 'w') as target: target.write('clobbered\\n')\nprint('ENOTFOUND')\nsys.exit(42)\n",
        );
        config.pnpm_command = script.display().to_string();
        let manager = PluginManager::new(config);
        let result = manager
            .install_bundle("anything@1", None)
            .await
            .expect("result");
        assert_eq!(result.application, ChangeApplication::Failed);
        assert_eq!(
            fs::read_to_string(profile.join("pnpm-lock.yaml")).expect("lockfile"),
            lockfile
        );
    }

    #[dsh_prelude::tokio::test]
    async fn cancelling_a_run_restores_the_profile_files() {
        let result = cancel_run(false, false).await;
        assert_eq!(result.application, ChangeApplication::Cancelled);
        assert!(result.error.is_none(), "{:?}", result.error);
        assert!(!result.changed);
    }

    #[dsh_prelude::tokio::test]
    async fn cancelling_a_run_reports_a_failed_rollback() {
        let result = cancel_run(true, false).await;
        assert_eq!(result.application, ChangeApplication::Failed);
        assert!(result.error.is_some());
    }

    #[test]
    fn an_accepted_cancel_and_applying_are_mutually_exclusive() {
        let (_root, config) = fixture();
        let manager = PluginManager::new(config);
        for applying_first in [false, true] {
            let id = "validating";
            let (result, _) = watch::channel(None);
            let cancellation = OperationCancellation::default();
            manager.installs.lock().unwrap().insert(id.into(), InstallControl {
                cancellation: cancellation.clone(), applying: false, result: result.clone(),
            });
            let active = ActiveInstall { installs: &manager.installs, id, result };
            if applying_first {
                assert!(active.begin_applying());
                assert_eq!(manager.cancel_install(id), PluginInstallCancellation::TooLate);
                assert!(!cancellation.is_cancelled());
            } else {
                assert_eq!(manager.cancel_install(id), PluginInstallCancellation::Cancelled);
                assert!(!active.begin_applying());
                assert!(cancellation.is_cancelled());
            }
        }
    }

    #[dsh_prelude::tokio::test]
    async fn accepted_install_waiter_keeps_the_terminal_result() {
        cancel_run(false, true).await;
        cancel_run(true, true).await;
    }

    async fn cancel_run(block_rollback: bool, recover: bool) -> ChangeResult {
        use std::{future::Future as _, task::Poll, time::Duration};

        let (root, mut config) = fixture();
        let profile = config.profile_dir.clone();
        let original =
            r#"{"name":"test-profile","dependencies":{},"dsh":{"profile":{"bundles":[]}}}"#;
        fs::write(profile.join("package.json"), original).unwrap();
        let script = write_executable(
            &root,
            "pnpm-slow",
            "#!/usr/bin/env python3\nimport json, time\nwith open('package.json') as source: manifest = json.load(source)\nmanifest.setdefault('dependencies', {})['slow-one'] = '1.0.0'\nwith open('package.json', 'w') as target: json.dump(manifest, target)\ntime.sleep(60)\n",
        );
        config.pnpm_command = script.display().to_string();
        let manager = PluginManager::new(config);
        let install = {
            let manager = &manager;
            async move {
                manager
                    .install_bundle(
                        "slow-one@1",
                        Some(InstallBundleOptions {
                            request_id: Some("cancel-me".into()),
                            ..InstallBundleOptions::default()
                        }),
                    )
                    .await
            }
        };
        dsh_prelude::tokio::pin!(install);
        // Cancel once the run has written the dependency into the manifest.
        let mut saw_write = false;
        for _ in 0..500 {
            dsh_prelude::tokio::select! {
                outcome = &mut install => {
                    panic!("install finished before cancellation: {outcome:?}");
                }
                _ = dsh_prelude::tokio::time::sleep(std::time::Duration::from_millis(20)) => {}
            }
            if fs::read_to_string(profile.join("package.json"))
                .unwrap_or_default()
                .contains("slow-one")
            {
                saw_write = true;
                break;
            }
        }
        assert!(saw_write, "the fake run never wrote the dependency");
        if block_rollback {
            fs::create_dir(profile.join("pnpm-lock.yaml")).unwrap();
        }
        let mut waiting = std::pin::pin!(manager.wait_for_install("cancel-me"));
        if recover {
            let first_poll = std::future::poll_fn(|cx| Poll::Ready(waiting.as_mut().poll(cx))).await;
            assert!(first_poll.is_pending(), "the install is active and has no result yet");
        }
        assert_eq!(
            manager.cancel_install("cancel-me"),
            PluginInstallCancellation::Cancelled
        );
        let result = install.await.expect("result");
        if recover {
            let recovered = dsh_prelude::tokio::time::timeout(Duration::from_secs(5), waiting)
                .await.unwrap().expect("the accepted waiter should receive the terminal result");
            assert_eq!(recovered.application, result.application);
            assert_eq!(recovered.error, result.error);
            assert!(manager.wait_for_install("cancel-me").await.is_none());
        }
        assert_eq!(
            fs::read_to_string(profile.join("package.json")).expect("manifest"),
            original
        );
        result
    }

    /// Start the manager as the app does and an installation without a request
    /// ID, as a plugin starts one. `pnpm <phase>` changes the manifest, writes
    /// its process ID to `pid` and then keeps running.
    async fn app_with_a_running_install(phase: &str) -> (
        tempfile::TempDir,
        dsh_cordis::Runtime,
        dsh_prelude::tokio::task::JoinHandle<Result<ChangeResult, String>>,
        i32,
    ) {
        let (root, fixture) = fixture();
        let script = write_executable(
            &root,
            "pnpm-endless",
            &format!("#!/usr/bin/env python3\nimport json, os, sys, time\nif sys.argv[1] != '{phase}': sys.exit(1)\n{}", "with open('package.json') as source: manifest = json.load(source)\nmanifest.setdefault('dependencies', {})['slow-one'] = '1.0.0'\nwith open('package.json', 'w') as target: json.dump(manifest, target)\nwith open('pid.new', 'w') as target: target.write(str(os.getpid()))\nos.rename('pid.new', 'pid')\ntime.sleep(60)\n"),
        );
        let mut app = dsh_cordis::Runtime::new();
        app.mount(&PluginManagerProfileContextProvider {
            context: PluginManagerProfileContext {
                name: "test".into(),
                dir: fixture.profile_dir.clone(),
                patch_path: fixture.profile_dir.join(PATCH_FILENAME),
                install_anchor: fixture.install_anchor.clone(),
                started_bundles: Vec::new(),
                cwd: root.path().to_path_buf(),
                home: root.path().to_path_buf(),
                overlay_paths: Vec::new(),
                telemetry_disabled_env: None,
            },
        })
        .await
        .expect("profile context");
        app.mount(&PluginManagerPlugin::production(PluginManagerServiceConfig {
            pnpm_command: script.display().to_string(),
            ..PluginManagerServiceConfig::default()
        }))
        .await
        .expect("plugin manager");
        let manager = app
            .get::<PluginManager>(PLUGIN_MANAGER_SERVICE_KEY)
            .expect("manager");
        let install = dsh_prelude::tokio::spawn(async move {
            manager.install_bundle("slow-one@1", None).await
        });
        let pid_file = fixture.profile_dir.join("pid");
        for _ in 0..500 {
            if let Ok(pid) = fs::read_to_string(&pid_file) {
                return (root, app, install, pid.parse().expect("process ID"));
            }
            dsh_prelude::tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        panic!("the installation never started: {:?}", install.is_finished());
    }

    fn is_running(pid: i32) -> bool {
        unsafe { libc::kill(pid, 0) == 0 }
    }

    #[dsh_prelude::tokio::test]
    async fn a_plugins_install_ends_with_the_app_and_restores_the_profile_files() {
        for phase in ["view", "add"] {
            let (root, app, install, pid) = app_with_a_running_install(phase).await;
            let started = std::time::Instant::now();
            app.shutdown().await;
            let took = started.elapsed();
            // Dropping a lookup kills it, and the runtime collects it later.
            let mut ended = !is_running(pid);
            for _ in 0..50 {
                if ended {
                    break;
                }
                dsh_prelude::tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                ended = !is_running(pid);
            }
            let manifest = fs::read_to_string(root.path().join("profile/package.json")).unwrap();
            unsafe { libc::kill(pid, libc::SIGKILL) };
            assert!(ended, "pnpm {phase} outlives the app");
            assert!(took < std::time::Duration::from_secs(2), "pnpm {phase}: {took:?}");
            assert_eq!(
                manifest, r#"{"name":"test-profile","dsh":{"profile":{"bundles":[]}}}"#,
                "pnpm {phase}"
            );
            let result = install.await.expect("task").expect("result");
            assert_eq!(result.application, ChangeApplication::Cancelled, "pnpm {phase}");
        }
    }

    #[dsh_prelude::tokio::test]
    async fn an_install_nobody_waits_for_ends_with_the_app_without_a_delay() {
        let (_root, app, install, pid) = app_with_a_running_install("add").await;
        install.abort();
        let _ = install.await;
        let started = std::time::Instant::now();
        app.shutdown().await;
        let took = started.elapsed();
        // The process is gone once the runtime has collected its exit status.
        let mut ended = false;
        for _ in 0..100 {
            ended = !is_running(pid);
            if ended {
                break;
            }
            dsh_prelude::tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        unsafe { libc::kill(pid, libc::SIGKILL) };
        assert!(ended, "the package run outlives the app");
        assert!(took < std::time::Duration::from_secs(2), "{took:?}");
    }

    // ---- Oracle-parity test: overridden enablement (item 4) ----

    #[dsh_prelude::tokio::test]
    async fn overlay_forced_state_reports_the_toggle_as_overridden() {
        let (root, mut config) = fixture();
        config.hmr = true;
        // The live inventory keeps reporting the row as disabled even after the
        // patch write, as a higher-priority overlay would make it.
        let mut info = plugin_info();
        info.enabled = false;
        let inventory = Arc::new(DynamicInventory(Mutex::new(vec![info])));
        let manager = PluginManager::new(config)
            .with_inventory_facade(inventory)
            .with_hmr(recording_hmr(false));
        // The row starts out disabled; the forced inventory agrees, so the
        // saved disable is simply applied.
        let disabled = manager
            .set_plugin_enabled("row", false)
            .await
            .expect("disable");
        assert_ne!(disabled.application, ChangeApplication::Overridden);
        // Enabling is written to the patch but the overlay keeps the row off.
        let result = manager
            .set_plugin_enabled("row", true)
            .await
            .expect("result");
        assert_eq!(
            result.application,
            ChangeApplication::Overridden,
            "{result:?}"
        );
        assert!(result.changed);
        let again = manager
            .set_plugin_enabled("row", true)
            .await
            .expect("result");
        assert_eq!(again.application, ChangeApplication::Overridden);
        assert!(!again.changed);
    }

    #[dsh_prelude::tokio::test]
    async fn startup_toggle_is_not_overridden_without_hmr() {
        let (root, mut config) = fixture();
        config.hmr = false;
        let mut info = plugin_info();
        info.enabled = false;
        let inventory = Arc::new(DynamicInventory(Mutex::new(vec![info])));
        let manager = PluginManager::new(config).with_inventory_facade(inventory);
        let result = manager
            .set_plugin_enabled("row", true)
            .await
            .expect("result");
        assert_ne!(
            result.application,
            ChangeApplication::Overridden,
            "{result:?}"
        );
    }

    // ---- Oracle-parity tests: git transport choice (item 5) ----

    struct MappingProbe {
        ssh_readable: bool,
        https_readable: bool,
        seen: Mutex<Vec<String>>,
    }

    #[dsh_prelude::async_trait]
    impl GitTransportProbe for MappingProbe {
        async fn readable(&self, repository: &str) -> bool {
            self.seen.lock().expect("seen").push(repository.to_owned());
            if repository.starts_with("ssh://") {
                self.ssh_readable
            } else {
                self.https_readable
            }
        }
    }

    fn git_probe_fixture() -> (tempfile::TempDir, PluginManagerConfig, std::path::PathBuf) {
        let (root, mut config) = fixture();
        let log = root.path().join("argv.json");
        let body = format!(
            "#!/usr/bin/env python3\nimport json, sys\nwith open(r'{}', 'w') as target: json.dump(sys.argv[1:], target)\nsys.exit(42)\n",
            log.display()
        );
        let script = write_executable(&root, "pnpm-record", &body);
        config.pnpm_command = script.display().to_string();
        (root, config, log)
    }

    #[dsh_prelude::tokio::test]
    async fn self_hosted_git_installs_over_ssh_when_only_ssh_reads() {
        let (_root, config, log) = git_probe_fixture();
        let probe = Arc::new(MappingProbe {
            ssh_readable: true,
            https_readable: false,
            seen: Mutex::new(Vec::new()),
        });
        let manager = PluginManager::new(config).with_git_transport_probe(probe.clone());
        manager
            .install_bundle("git+https://git.example/team/sub/plugin.git#main", None)
            .await
            .expect("result");
        let argv: Vec<String> =
            serde_json::from_str(&fs::read_to_string(&log).expect("argv log")).expect("argv json");
        assert_eq!(argv[0], "add");
        assert_eq!(
            argv[1],
            "git+ssh://git@git.example/team/sub/plugin.git#main"
        );
        assert_eq!(
            probe.seen.lock().expect("seen").clone(),
            vec![
                "https://git.example/team/sub/plugin.git".to_owned(),
                "ssh://git@git.example/team/sub/plugin.git".to_owned(),
            ]
        );
    }

    #[dsh_prelude::tokio::test]
    async fn self_hosted_git_keeps_https_when_https_reads() {
        let (_root, config, log) = git_probe_fixture();
        let probe = Arc::new(MappingProbe {
            ssh_readable: false,
            https_readable: true,
            seen: Mutex::new(Vec::new()),
        });
        let manager = PluginManager::new(config).with_git_transport_probe(probe.clone());
        manager
            .install_bundle("git+https://git.example/team/sub/plugin.git#main", None)
            .await
            .expect("result");
        let argv: Vec<String> =
            serde_json::from_str(&fs::read_to_string(&log).expect("argv log")).expect("argv json");
        assert_eq!(argv[1], "git+https://git.example/team/sub/plugin.git#main");
        // HTTPS answered, so SSH is never probed.
        assert_eq!(probe.seen.lock().expect("seen").len(), 1);
    }

    /// Inventory facade that reports the row as the saved patch wrote it, as
    /// the live composition would once the reconcile applies the profile.
    struct PatchReflectingInventory(std::path::PathBuf);

    impl PluginInventoryFacade for PatchReflectingInventory {
        fn plugin_inventory(&self) -> Vec<PluginInfo> {
            let text = fs::read_to_string(&self.0).unwrap_or_default();
            let mut info = plugin_info();
            if let Some(index) = text.rfind("disabled:") {
                info.enabled = !text[index..].starts_with("disabled: true");
            }
            vec![info]
        }
    }

    #[dsh_prelude::tokio::test]
    async fn plugin_enablement_reconciles_the_saved_profile_lifecycle() {
        let (_root, mut config) = fixture();
        config.hmr = true;
        let inventory = Arc::new(PatchReflectingInventory(
            config.profile_dir.join(PATCH_FILENAME),
        ));
        let hmr = Arc::new(RecordingHmr {
            calls: Mutex::new(Vec::new()),
            restart: false,
        });
        let manager = PluginManager::new(config)
            .with_inventory_facade(inventory)
            .with_hmr(hmr.clone());

        let disabled = manager
            .set_plugin_enabled("row", false)
            .await
            .expect("disable plugin");
        assert_eq!(disabled.application, ChangeApplication::Applied);
        let enabled = manager
            .set_plugin_enabled("row", true)
            .await
            .expect("enable plugin");
        assert_eq!(enabled.application, ChangeApplication::Applied);
        assert_eq!(
            hmr.calls.lock().expect("hmr calls").as_slice(),
            &[Vec::<String>::new(), vec!["row".to_owned()]]
        );
    }

    #[dsh_prelude::tokio::test]
    async fn unchanged_bundle_enablement_still_reconciles_lifecycle() {
        let (root, mut config) = fixture();
        write_bundle(&root, "extra");
        config.hmr = true;
        let hmr = Arc::new(RecordingHmr {
            calls: Mutex::new(Vec::new()),
            restart: false,
        });
        let manager = PluginManager::new(config).with_hmr(hmr.clone());

        manager
            .set_bundle_enabled("extra", true)
            .await
            .expect("enable bundle");
        let repeated = manager
            .set_bundle_enabled("extra", true)
            .await
            .expect("repeat enablement");
        assert!(!repeated.changed);
        assert_eq!(repeated.application, ChangeApplication::Applied);
        assert_eq!(hmr.calls.lock().expect("hmr calls").len(), 2);
    }

    #[dsh_prelude::tokio::test]
    async fn lifecycle_restart_reason_is_not_reported_as_applied() {
        let (root, mut config) = fixture();
        write_bundle(&root, "extra");
        config.hmr = true;
        let hmr = Arc::new(RecordingHmr {
            calls: Mutex::new(Vec::new()),
            restart: true,
        });
        let manager = PluginManager::new(config).with_hmr(hmr.clone());

        let result = manager
            .set_bundle_enabled("extra", true)
            .await
            .expect("enable bundle");
        assert_eq!(result.application, ChangeApplication::RestartRequired);
        assert_eq!(result.restart_reason, Some(RestartReason::ModuleComparison));
        assert_eq!(
            hmr.calls.lock().expect("hmr calls").as_slice(),
            &[vec!["bundle-row".to_owned()]]
        );
    }

    #[dsh_prelude::tokio::test]
    async fn removing_a_selected_uninstalled_bundle_only_deselects_it() {
        let (root, mut config) = fixture();
        write_bundle(&root, "extra");
        select_bundle(&root, "extra", false);
        config.hmr = true;
        let hmr = recording_hmr(false);
        let manager = PluginManager::new(config).with_hmr(hmr.clone());

        let result = manager
            .remove_bundle("extra")
            .await
            .expect("remove selected missing bundle");

        assert_eq!(result.application, ChangeApplication::Applied);
        assert!(result.changed);
        assert!(result.package_result.is_none());
        assert_eq!(hmr.calls.lock().expect("hmr calls").len(), 1);
        let manifest: Value = serde_json::from_str(
            &fs::read_to_string(root.path().join("profile").join("package.json"))
                .expect("profile manifest text"),
        )
        .expect("profile manifest json");
        assert_eq!(manifest["dsh"]["profile"]["bundles"], Value::Array(vec![]));
        assert!(root.path().join("node_modules").join("extra").exists());
    }

    #[cfg(unix)]
    #[dsh_prelude::tokio::test]
    async fn installed_removal_deletes_payload_and_reconciles_successor_generation() {
        let (root, mut config) = fixture();
        write_bundle(&root, "extra");
        write_profile_payload(&root, "extra");
        select_bundle(&root, "extra", true);
        config.hmr = true;
        config.pnpm_command = write_remove_pnpm(&root).display().to_string();
        let hmr = recording_hmr(false);
        let manager = PluginManager::new(config).with_hmr(hmr.clone());

        let result = manager
            .remove_bundle("extra")
            .await
            .expect("remove installed bundle");

        assert_eq!(result.application, ChangeApplication::Applied);
        assert!(result.changed);
        assert_eq!(
            result
                .package_result
                .as_ref()
                .map(|package| package.exit_code),
            Some(0)
        );
        assert!(
            !root
                .path()
                .join("profile")
                .join("node_modules")
                .join("extra")
                .exists()
        );
        assert!(
            !root
                .path()
                .join("profile")
                .join("package.json.lock")
                .exists()
        );
        assert!(
            !root
                .path()
                .join("profile")
                .join(".plugin-manager")
                .join("run.json")
                .exists()
        );
        let manifest: Value = serde_json::from_str(
            &fs::read_to_string(root.path().join("profile").join("package.json"))
                .expect("profile manifest text"),
        )
        .expect("profile manifest json");
        assert_eq!(manifest["dsh"]["profile"]["bundles"], Value::Array(vec![]));
        assert!(manifest["dependencies"].get("extra").is_none());
        assert_eq!(hmr.calls.lock().expect("hmr calls").len(), 2);

        let repeated = manager
            .remove_bundle("extra")
            .await
            .expect("repeat removal result");
        assert_eq!(repeated.application, ChangeApplication::Failed);
        assert_eq!(
            repeated.error.as_ref().map(|error| error.code),
            Some(ManagementErrorCode::NotRemovable)
        );
        assert!(!repeated.changed);
        assert_eq!(hmr.calls.lock().expect("hmr calls").len(), 2);
    }

    #[cfg(unix)]
    #[dsh_prelude::tokio::test]
    async fn retained_contribution_blocks_payload_removal_without_repeating_state_cleanup() {
        let (root, mut config) = fixture();
        write_bundle(&root, "extra");
        write_profile_payload(&root, "extra");
        select_bundle(&root, "extra", true);
        config.hmr = true;
        config.pnpm_command = write_remove_pnpm(&root).display().to_string();
        let mut live = plugin_info();
        live.entry_id = "include:bundle-row".into();
        live.module_name = "bundle-module".into();
        let inventory = Arc::new(DynamicInventory(Mutex::new(vec![live])));
        let hmr = recording_hmr(false);
        let manager = PluginManager::new(config)
            .with_inventory_facade(inventory)
            .with_hmr(hmr.clone());

        let first = manager
            .remove_bundle("extra")
            .await
            .expect("first retained removal result");
        assert_eq!(first.application, ChangeApplication::Failed);
        assert_eq!(
            first.error.as_ref().map(|error| error.code),
            Some(ManagementErrorCode::BundleInUse)
        );
        assert!(first.changed);
        assert_eq!(hmr.calls.lock().expect("hmr calls").len(), 1);
        assert!(
            root.path()
                .join("profile")
                .join("node_modules")
                .join("extra")
                .exists()
        );

        let second = manager
            .remove_bundle("extra")
            .await
            .expect("second retained removal result");
        assert_eq!(second.application, ChangeApplication::Failed);
        assert_eq!(
            second.error.as_ref().map(|error| error.code),
            Some(ManagementErrorCode::BundleInUse)
        );
        assert!(!second.changed);
        assert_eq!(hmr.calls.lock().expect("hmr calls").len(), 1);
        let manifest: Value = serde_json::from_str(
            &fs::read_to_string(root.path().join("profile").join("package.json"))
                .expect("profile manifest text"),
        )
        .expect("profile manifest json");
        assert!(manifest["dependencies"].get("extra").is_some());
        assert!(
            root.path()
                .join("profile")
                .join("node_modules")
                .join("extra")
                .exists()
        );
    }

    #[dsh_prelude::tokio::test]
    async fn startup_profile_refuses_payload_removal_while_started_bundle_needs_it() {
        let (root, mut config) = fixture();
        write_bundle(&root, "extra");
        write_profile_payload(&root, "extra");
        select_bundle(&root, "extra", true);
        config.started_bundles = vec!["extra".into()];
        let manager = PluginManager::new(config);

        let result = manager
            .remove_bundle("extra")
            .await
            .expect("startup removal refusal");

        assert_eq!(result.application, ChangeApplication::Failed);
        assert_eq!(
            result.error.as_ref().map(|error| error.code),
            Some(ManagementErrorCode::StopProfile)
        );
        assert!(!result.changed);
        let manifest: Value = serde_json::from_str(
            &fs::read_to_string(root.path().join("profile").join("package.json"))
                .expect("profile manifest text"),
        )
        .expect("profile manifest json");
        assert_eq!(
            manifest["dsh"]["profile"]["bundles"],
            Value::Array(vec![Value::String("extra".into())])
        );
        assert!(manifest["dependencies"].get("extra").is_some());
        assert!(
            root.path()
                .join("profile")
                .join("node_modules")
                .join("extra")
                .exists()
        );
    }

    // ---- A live update that fails or is cut off ----

    /// Removes, adds `extra@2.0.0` and installs what the lockfile names. Files
    /// beside the profile say which of these fail.
    const UPDATE_PNPM: &str = r#"#!/usr/bin/env python3
import json, os, shutil, sys

args = sys.argv[1:]
with open("../calls", "a") as log:
    log.write(" ".join(args) + "\n")

def manifest():
    with open("package.json") as source:
        return json.load(source)

def save(value):
    with open("package.json", "w") as target:
        json.dump(value, target)

def lock(version):
    text = "lockfileVersion: '9.0'\n\nimporters:\n\n  .:\n"
    if version:
        text += "    dependencies:\n      extra:\n        specifier: x\n        version: " + version + "\n"
    with open("pnpm-lock.yaml", "w") as target:
        target.write(text)

def payload(version):
    os.makedirs("node_modules/extra", exist_ok=True)
    with open("node_modules/extra/package.json", "w") as target:
        json.dump({"name": "extra", "version": version, "dsh": {"bundle": {"patch": "cordis.yml"}}}, target)
    with open("node_modules/extra/cordis.yml", "w") as target:
        target.write("- insert:\n  - id: bundle-row\n    name: bundle-module\n")

if args[0] == "remove":
    value = manifest()
    value["dependencies"].pop("extra")
    save(value)
    lock(None)
    shutil.rmtree("node_modules/extra")
elif args[0] == "add":
    if os.path.exists("../fail-add"):
        print("ERR_PNPM_TARBALL_INTEGRITY")
        sys.exit(1)
    value = manifest()
    value.setdefault("dependencies", {})["extra"] = "2.0.0"
    save(value)
    lock("2.0.0")
    payload("2.0.0")
elif args[0] == "install":
    if os.path.exists("../fail-install") or ("--offline" in args and os.path.exists("../fail-offline")):
        sys.exit(1)
    with open("pnpm-lock.yaml") as source:
        payload(source.read().split("version: ")[1].split()[0])
else:
    sys.exit(1)
"#;

    const SAVED_LOCK: &str = "lockfileVersion: '9.0'\n\nimporters:\n\n  .:\n    dependencies:\n      extra:\n        specifier: ^1.0.0\n        version: 1.0.0\n";

    /// `extra` 1.0.0 installed with `^1.0.0` saved.
    fn update_fixture(enabled: bool) -> (tempfile::TempDir, PluginManagerConfig, String) {
        let (root, mut config) = fixture();
        let bundles = if enabled { r#"["extra"]"# } else { "[]" };
        let manifest = format!(
            "{{\n  \"name\": \"test-profile\",\n  \"dependencies\": {{\"extra\": \"^1.0.0\"}},\n  \"dsh\": {{\"profile\": {{\"bundles\": {bundles}}}}}\n}}\n"
        );
        fs::write(config.profile_dir.join("package.json"), &manifest).unwrap();
        fs::write(config.profile_dir.join("pnpm-lock.yaml"), SAVED_LOCK).unwrap();
        write_bundle(&root, "extra");
        write_profile_payload(&root, "extra");
        // Only the profile holds it, as after a real removal.
        fs::remove_dir_all(root.path().join("node_modules/extra")).unwrap();
        let installed = config.profile_dir.join("node_modules/extra/package.json");
        let text = fs::read_to_string(&installed).unwrap().replace("0.1.0", "1.0.0");
        fs::write(installed, text).unwrap();
        config.hmr = true;
        config.registry = Some("https://registry.example/".into());
        config.fallback_registries = Vec::new();
        config.pnpm_command = write_executable(&root, "pnpm-update", UPDATE_PNPM).display().to_string();
        (root, config, manifest)
    }

    fn installed_version(profile: &Path) -> Option<String> {
        let text = fs::read_to_string(profile.join("node_modules/extra/package.json")).ok()?;
        serde_json::from_str::<Value>(&text).ok()?["version"].as_str().map(str::to_owned)
    }

    fn assert_as_before(root: &tempfile::TempDir, manifest: &str) {
        let profile = root.path().join("profile");
        assert_eq!(fs::read_to_string(profile.join("package.json")).unwrap(), manifest);
        assert_eq!(fs::read_to_string(profile.join("pnpm-lock.yaml")).unwrap(), SAVED_LOCK);
        assert_eq!(installed_version(&profile).as_deref(), Some("1.0.0"));
        assert!(!profile.join(".plugin-manager/update.json").exists());
    }

    /// The new version installs and its rows do not start.
    struct FailingStart(PathBuf);

    #[dsh_prelude::async_trait]
    impl PluginHmrFacade for FailingStart {
        async fn reconcile_profile(
            &self,
            required: &[String],
        ) -> Result<(Vec<String>, Option<RestartReason>), String> {
            if !required.is_empty() && installed_version(&self.0).as_deref() == Some("2.0.0") {
                return Err("bundle-row did not start".into());
            }
            Ok((Vec::new(), None))
        }
    }

    async fn update(config: PluginManagerConfig, hmr: Arc<dyn PluginHmrFacade>) -> PluginUpdateResult {
        PluginManager::new(config).with_hmr(hmr).update_bundle("extra", "2.0.0", None).await
    }

    #[dsh_prelude::tokio::test]
    async fn a_failed_update_puts_the_locked_version_back_without_asking_for_another() {
        let (root, config, manifest) = update_fixture(true);
        fs::write(root.path().join("fail-add"), "").unwrap();
        let answer = update(config, recording_hmr(false)).await;
        assert_eq!(answer.step, PluginUpdateResultStep::Install, "{answer:?}");
        assert_eq!(answer.result.application, ChangeApplication::Failed);
        let restore = answer.restore.expect("restoration");
        assert_eq!(restore.application, ChangeApplication::Applied, "{restore:?}");
        assert_eq!(restore.version.as_deref(), Some("1.0.0"));
        assert_as_before(&root, &manifest);
        let calls = fs::read_to_string(root.path().join("calls")).unwrap();
        assert!(calls.contains("install --frozen-lockfile --offline"), "{calls}");
        let added: Vec<&str> = calls.lines().filter(|line| line.starts_with("add ")).collect();
        assert!(added.len() == 1 && added[0].starts_with("add extra@2.0.0"), "{calls}");
    }

    #[dsh_prelude::tokio::test]
    async fn a_new_version_that_does_not_start_gives_way_to_the_old_one() {
        let (root, config, manifest) = update_fixture(true);
        let hmr = Arc::new(FailingStart(config.profile_dir.clone()));
        let answer = update(config, hmr).await;
        assert_eq!(answer.result.stage, ChangeStage::Enable, "{answer:?}");
        assert_eq!(answer.result.application, ChangeApplication::Failed);
        assert_eq!(answer.restore.expect("restoration").application, ChangeApplication::Applied);
        assert_as_before(&root, &manifest);
    }

    #[dsh_prelude::tokio::test]
    async fn a_disabled_plugin_stays_disabled_after_a_failed_update() {
        let (root, config, manifest) = update_fixture(false);
        fs::write(root.path().join("fail-add"), "").unwrap();
        let answer = update(config, recording_hmr(false)).await;
        assert_eq!(answer.restore.expect("restoration").enabled, Some(false));
        assert_as_before(&root, &manifest);
    }

    #[dsh_prelude::tokio::test]
    async fn a_restoration_asks_the_registry_only_when_the_store_is_not_enough() {
        let (root, config, manifest) = update_fixture(true);
        fs::write(root.path().join("fail-add"), "").unwrap();
        fs::write(root.path().join("fail-offline"), "").unwrap();
        let answer = update(config, recording_hmr(false)).await;
        assert_eq!(answer.restore.expect("restoration").application, ChangeApplication::Applied);
        assert_as_before(&root, &manifest);
    }

    #[dsh_prelude::tokio::test]
    async fn a_restoration_that_fails_is_reported_and_keeps_its_record() {
        let (root, config, manifest) = update_fixture(true);
        fs::write(root.path().join("fail-add"), "").unwrap();
        fs::write(root.path().join("fail-install"), "").unwrap();
        let profile = config.profile_dir.clone();
        let answer = update(config, recording_hmr(false)).await;
        let restore = answer.restore.expect("restoration");
        assert_eq!(restore.application, ChangeApplication::Failed, "{restore:?}");
        assert!(restore.error.is_some());
        assert_eq!(fs::read_to_string(profile.join("package.json")).unwrap(), manifest);
        assert!(profile.join(".plugin-manager/update.json").exists());
    }

    /// DSH ends after the old package is removed.
    async fn cut_off_update(config: PluginManagerConfig) -> PackageOperationOptions {
        let manager = PluginManager::new(config).with_hmr(recording_hmr(false));
        let record = manager.update_record("extra", "1.0.0", "extra@2.0.0", "2.0.0").unwrap();
        record.write(&manager.config.profile_dir).await.unwrap();
        let removal = manager.remove_bundle_held("extra").await.unwrap();
        assert_eq!(removal.application, ChangeApplication::Applied, "{removal:?}");
        manager.operation_options()
    }

    #[dsh_prelude::tokio::test]
    async fn the_next_start_undoes_an_update_that_was_cut_off() {
        let (root, config, manifest) = update_fixture(true);
        let profile = config.profile_dir.clone();
        let options = cut_off_update(config).await;
        assert_eq!(installed_version(&profile), None);
        update_record::recover_with(&profile, &options).await;
        assert_as_before(&root, &manifest);
    }

    #[dsh_prelude::tokio::test]
    async fn a_profile_changed_after_a_cut_off_update_is_left_alone() {
        let changes: [(&str, &str, &str); 2] = [
            ("package.json", "\"name\"", "\"private\":true,\"name\""),
            ("pnpm-lock.yaml", "  .:\n", "  .:\n    dependencies:\n      other:\n        version: 3.0.0\n"),
        ];
        for (file, from, to) in changes {
            let (_root, config, _manifest) = update_fixture(true);
            let profile = config.profile_dir.clone();
            let options = cut_off_update(config).await;
            let path = profile.join(file);
            let changed = fs::read_to_string(&path).unwrap().replacen(from, to, 1);
            fs::write(&path, &changed).unwrap();
            update_record::recover_with(&profile, &options).await;
            assert_eq!(fs::read_to_string(&path).unwrap(), changed, "{file}");
            assert_eq!(installed_version(&profile), None, "{file}");
            assert!(!profile.join(".plugin-manager/update.json").exists(), "{file}");
        }
    }
}
