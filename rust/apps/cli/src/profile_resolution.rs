use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    path::{Path, PathBuf},
    process::Command,
    sync::Arc,
    time::{Duration, Instant},
};

use dsh_boot_app_boot::units::u093a::{
    self as app_boot, Composition, LegacyModule, LegacyResolver, Registry,
};
use dsh_boot_app_boot::units::u093c::collect::file_url;
use dsh_cordis::js_bridge::{HostProgram, NodeJsBridge, NodeJsBridgeConfig};
use dsh_prelude::{
    anyhow::{Context as _, Result, anyhow, ensure},
    serde_json,
};

pub struct ProfileResolution {
    pub profile: app_boot::profile::Profile,
    pub resolution: app_boot::RuntimeResolution,
    pub bridge: Arc<NodeJsBridge>,
    pub lazy_snapshot: app_boot::lazy_recordings::LazyBootSnapshot,
}

fn lazy_scan_enabled(value: Option<&str>) -> bool {
    !matches!(value, Some("off" | "0" | "false"))
}

/// How many threads read the packages of a profile. The window opens at the
/// same time, and more threads than this make its first picture later.
const PACKAGE_READERS: usize = 3;

pub fn prepare_profile_resolution(
    composition: &Composition,
    install_directory: &Path,
    home: &Path,
    registry: &mut Registry,
) -> Result<ProfileResolution> {
    let readers = rayon::ThreadPoolBuilder::new().num_threads(PACKAGE_READERS).build()?;
    let mut legacy_entry_names = BTreeSet::new();
    collect_admitted_legacy_names(&composition.tree.entries, registry, &mut legacy_entry_names);
    let legacy_entries = legacy_entry_names.into_iter().collect::<Vec<_>>();
    tracing::info!(
        legacy_entries = legacy_entries.len(),
        "profile boot: materializing legacy payload"
    );
    let materialized = materialize_legacy_payload(install_directory, home, &legacy_entries)?;
    tracing::info!(
        packages = materialized
            .as_ref()
            .map_or(0, |payload| payload.packages.len()),
        "profile boot: legacy payload settled"
    );

    let install_anchor = install_anchor(install_directory);
    // Packaged oracle installations carry the product plugin closure inside the
    // installation's own `node_modules` because the CLI is itself an npm
    // package. A closure is needed here only when an admitted row truly remains
    // JavaScript: rows bound to native factories never enter the payload, and
    // source checkouts resolve their product packages from the checkout. When
    // a closure-less native binary distribution does admit JavaScript, the
    // oracle-faithful fallback materializes the published npm closure once per
    // closure version below the Harness home.
    let npm_closure = if !legacy_entries.is_empty()
        && materialized.is_none()
        && !install_directory
            .join("node_modules/@deepseek-ai/dsh/package.json")
            .is_file()
    {
        ensure_npm_closure(home)?
    } else {
        None
    };
    let resolution_profile = app_boot::profile::load_profile_directory(
        "dsh",
        &composition.directory,
        &install_anchor,
        true,
    )
    .map_err(|message| anyhow!(message))?;
    let mut resolution = readers
        .install(|| {
            app_boot::profile::create_runtime_resolution(&install_anchor, Some(&resolution_profile), home)
        })
        .map_err(|message| anyhow!(message))?;
    if let Some(materialized) = &materialized {
        overlay_materialized_payload(&mut resolution, &install_anchor, &materialized.packages);
    }
    if let Some(closure_root) = &npm_closure {
        overlay_npm_closure(&mut resolution, closure_root)?;
    }
    let packages = resolution
        .entries
        .iter()
        .map(|entry| (entry.name.clone(), entry.package_dir.clone()))
        .collect();
    let resolution_loader = write_resolution_loader(home, &resolution)?;
    let mut bridge_config = bridge_config_with_loader(Some(&resolution_loader));
    // Oracle rule: a `!!js` config expression sees `baseUrl`, the resolution
    // base of the tree that declared it. Under a profile the oracle mounts one
    // root tree whose base is the profile directory
    // (`ctx.baseUrl = dirname(absoluteConfigPath) + '/'`), and every bundle and
    // user patch is inserted into that tree. Expressions such as
    // `createRequire(baseUrl).resolve('<profile plugin>/package.json')` must
    // therefore start from the profile directory; product packages still
    // resolve from there through the runtime resolution loader's interception
    // of installation-scope entries.
    bridge_config.config_eval_anchor = Some(profile_eval_anchor(&composition.directory));
    bridge_config.cwd = Some(dsh_boot_app_boot::units::u093a::directory_access::launch_directory().into());
    bridge_config.host_program = host_program(install_directory, &composition.directory);
    let bridge = Arc::new(NodeJsBridge::new(bridge_config));
    let legacy_resolver = Arc::new(RuntimeLegacyResolver {
        install_directory: install_directory.to_path_buf(),
        profile_directory: composition.directory.clone(),
        extra_base: npm_closure.clone(),
        packages,
    });
    let mut decision_registry = registry.clone();
    let scan_preset_mounter = Arc::new(app_boot::LoaderPresetMounter::new(
        registry.clone(),
        bridge.clone(),
        dsh_cordis::js_bridge::EvalScope::default(),
    ));
    if let Err(error) = app_boot::register_presets(&mut decision_registry, scan_preset_mounter) {
        tracing::warn!(%error, "lazy loader decision scan could not inventory preset factories");
    }
    let lazy_store = app_boot::lazy_recordings::LazyRecordingStore::new(&composition.directory);
    let lazy_snapshot = app_boot::lazy_recordings::LazyBootSnapshot::new(lazy_store.clone());
    if lazy_scan_enabled(std::env::var("DSH_LAZY_SCAN").ok().as_deref()) {
        let scan_entries = composition.tree.entries.clone();
        let scan_resolver = legacy_resolver.clone();
        let scan_registry = decision_registry.clone();
        let scan_store = lazy_store.clone();
        let scan_snapshot = lazy_snapshot.clone();
        dsh_prelude::tokio::task::spawn_blocking(move || {
            readers.install(|| {
                report_lazy_decisions(
                    &scan_entries,
                    scan_resolver.as_ref(),
                    &scan_registry,
                    &scan_store,
                    &scan_snapshot,
                );
            });
        });
    } else {
        tracing::info!("lazy loader decision scan disabled");
    }
    registry.set_legacy_resolver(legacy_resolver);
    Ok(ProfileResolution {
        profile: resolution_profile,
        resolution,
        bridge,
        lazy_snapshot,
    })
}

/// The `baseUrl` a profile tree's `!!js` expressions see: the profile
/// directory as a directory URL, with its trailing separator, as the oracle
/// sets it.
fn profile_eval_anchor(profile_directory: &Path) -> PathBuf {
    let mut anchor = profile_directory.as_os_str().to_owned();
    if !profile_directory
        .as_os_str()
        .to_string_lossy()
        .ends_with(std::path::MAIN_SEPARATOR)
    {
        anchor.push(std::path::MAIN_SEPARATOR_STR);
    }
    PathBuf::from(anchor)
}

fn report_lazy_decisions(
    entries: &[serde_json::Value],
    resolver: &RuntimeLegacyResolver,
    registry: &Registry,
    store: &app_boot::lazy_recordings::LazyRecordingStore,
    snapshot: &app_boot::lazy_recordings::LazyBootSnapshot,
) {
    use app_boot::lazy_recordings::{
        LazyBootDecision, LazyDecision, LazyDecisionLookup, LazyRecordingKeyInputs,
        contains_js_expr, installed_package_path, resolve_entry_file, row_may_sleep,
    };
    use dsh_cordis::js_bridge::JsLazyModule;
    use rayon::prelude::*;

    fn collect_rows(value: &serde_json::Value, rows: &mut Vec<serde_json::Value>) {
        match value {
            serde_json::Value::Array(items) => {
                for item in items {
                    collect_rows(item, rows);
                }
            }
            serde_json::Value::Object(object) => {
                if object.contains_key("id") && object.contains_key("name") {
                    rows.push(value.clone());
                    if object.get("group").and_then(serde_json::Value::as_bool) == Some(true)
                        && let Some(children) =
                            object.get("config").and_then(serde_json::Value::as_array)
                    {
                        for child in children {
                            collect_rows(child, rows);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    let mut composition_rows = Vec::new();
    for row in entries {
        collect_rows(row, &mut composition_rows);
    }
    let mut rows = composition_rows
        .iter()
        .cloned()
        .map(|row| (row, None))
        .collect::<Vec<(serde_json::Value, Option<String>)>>();
    for definition_row in &composition_rows {
        if definition_row
            .get("name")
            .and_then(serde_json::Value::as_str)
            != Some("@deepseek-ai/dsh-agent-preset")
        {
            continue;
        }
        let config = definition_row
            .get("config")
            .cloned()
            .unwrap_or_else(|| serde_json::json!({}));
        let (Some(definition_id), Some(plugins)) = (
            config.get("id").and_then(serde_json::Value::as_str),
            config.get("plugins"),
        ) else {
            continue;
        };
        match app_boot::prepare_preset_entries(definition_id, plugins) {
            Ok(prepared) => {
                let scope = Some(format!("preset:{definition_id}"));
                for prepared_row in &prepared {
                    let mut scoped = Vec::new();
                    collect_rows(prepared_row, &mut scoped);
                    rows.extend(scoped.into_iter().map(|row| (row, scope.clone())));
                }
            }
            Err(error) => {
                tracing::warn!(preset = %definition_id, %error, "lazy loader decision scan skipped a preset document");
            }
        }
    }

    let scan_started = Instant::now();
    let decisions = rows
        .par_iter()
        .map(|(row, routing_scope)| {
            let Some(id) = row.get("id").and_then(serde_json::Value::as_str) else {
                return None;
            };
            let Some(name) = row.get("name").and_then(serde_json::Value::as_str) else {
                return None;
            };
            let config = row
                .get("config")
                .cloned()
                .unwrap_or_else(|| serde_json::json!({}));
            let decision = if row.get("group").and_then(serde_json::Value::as_bool) == Some(true) {
                ("group".to_owned(), None, Vec::new())
            } else if registry.native_factory(name, &config).is_some() {
                ("native".to_owned(), None, Vec::new())
            } else if contains_js_expr(&config) {
                (
                    "awake".to_owned(),
                    None,
                    vec!["unresolvedConfig".to_owned()],
                )
            } else {
                match resolver.resolve(id, name) {
                    Ok(Some(module)) if module.base_url.is_some() => {
                        let resolved =
                            resolve_entry_file(&module.specifier, module.base_url.as_deref())
                                .and_then(|entry| {
                                    store
                                        .package_content_hash_cached(&entry)
                                        .map(|content| (entry, content))
                                });
                        if let Some((entry, content)) = resolved {
                            let inputs = LazyRecordingKeyInputs::new(
                                id,
                                &module.specifier,
                                routing_scope.clone(),
                                content,
                                &config,
                                app_boot::compatibility::dsh_runtime_version(),
                            );
                            let key = inputs.key();
                            let (store_decision, recording) = store.decide_with_recording(&inputs);
                            let lazy_module = match (&store_decision, recording) {
                                (LazyDecision::AsleepCandidate { key }, Some(recording))
                                    if installed_package_path(&entry)
                                        && row_may_sleep(&module.specifier) =>
                                {
                                    recording
                                        .transitional_snapshot()
                                        .map(|snapshot| JsLazyModule {
                                            key: key.clone(),
                                            snapshot,
                                        })
                                }
                                _ => None,
                            };
                            snapshot.insert(
                                LazyDecisionLookup::new(
                                    id,
                                    &module.specifier,
                                    routing_scope.clone(),
                                    &config,
                                ),
                                LazyBootDecision {
                                    decision: store_decision.clone(),
                                    lazy_module,
                                },
                            );
                            match store_decision {
                                LazyDecision::NoRecording => (
                                    "awake".to_owned(),
                                    Some(key),
                                    vec!["noRecording".to_owned()],
                                ),
                                LazyDecision::AsleepCandidate { .. }
                                    if !row_may_sleep(&module.specifier) =>
                                {
                                    (
                                        "awake".to_owned(),
                                        Some(key),
                                        vec!["thirdParty".to_owned()],
                                    )
                                }
                                LazyDecision::AsleepCandidate { .. } => {
                                    ("asleep-candidate".to_owned(), Some(key), Vec::new())
                                }
                                LazyDecision::SessionLazyCandidate { events, .. } => {
                                    ("session-lazy-candidate".to_owned(), Some(key), events)
                                }
                                LazyDecision::Resident { reasons, .. } => {
                                    ("resident".to_owned(), Some(key), reasons)
                                }
                            }
                        } else {
                            ("awake".to_owned(), None, vec!["unresolved".to_owned()])
                        }
                    }
                    Ok(Some(_)) => ("awake".to_owned(), None, vec!["localPath".to_owned()]),
                    _ => ("awake".to_owned(), None, vec!["unresolved".to_owned()]),
                }
            };
            Some((
                id.to_owned(),
                name.to_owned(),
                routing_scope.clone(),
                decision,
            ))
        })
        .collect::<Vec<_>>();

    store.flush_package_hashes();
    tracing::info!(
        rows = rows.len(),
        elapsed_ms = scan_started.elapsed().as_secs_f64() * 1000.0,
        "lazy loader decision scan complete"
    );
    for (id, name, routing_scope, decision) in decisions.into_iter().flatten() {
        tracing::info!(
            row = %id,
            name = %name,
            routing_scope = ?routing_scope,
            decision = %decision.0,
            key = ?decision.1,
            reasons = ?decision.2,
            "lazy loader boot decision"
        );
    }
}

/// How the original would start its host for this profile. An application laid
/// out by `original-layout.sh` has the original's places; elsewhere plugins get
/// the host's file, from which they find its packages.
fn host_program(install_directory: &Path, profile: &Path) -> Option<HostProgram> {
    let resources = install_directory.canonicalize().ok()?;
    let packaged = resources.join("app.asar/dsh");
    let runtime = if packaged.is_dir() { &packaged } else { &resources };
    let entry = runtime.join("node_modules/@deepseek-ai/dsh-desktop-host/lib/index.js");
    if !entry.is_file() {
        return None;
    }
    let primary = resources.join("runtime/primary-runtime");
    let pnpm = primary.join("dependencies/pnpm/bin/pnpm.cjs");
    let mut arguments = vec![entry, runtime.clone(), profile.to_path_buf()];
    if pnpm.is_file() {
        arguments.extend([primary, pnpm, resources.join("runtime/bin")]);
    }
    Some(HostProgram {
        arguments: arguments.iter().map(|path| path.display().to_string()).collect(),
        resources: packaged.is_dir().then(|| resources.display().to_string()),
    })
}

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

/// Finds the installed package of a plugin without a native factory, which
/// then runs in the Node worker. Native factories always win. Like the
/// original, it runs any installed plugin; a first-party name whose package is
/// not installed is an error instead of a skipped row.
struct RuntimeLegacyResolver {
    install_directory: PathBuf,
    profile_directory: PathBuf,
    extra_base: Option<PathBuf>,
    packages: HashMap<String, PathBuf>,
}

impl LegacyResolver for RuntimeLegacyResolver {
    fn resolve(&self, _id: &str, name: &str) -> Result<Option<LegacyModule>> {
        use app_boot::startup_links;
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
        let Some(package_root) = valid_package_root(name) else {
            return Ok(None);
        };
        if startup_links::unreadable(&self.profile_directory, &package_root) {
            return Err(anyhow!(startup_links::UNREADABLE_LINK));
        }
        if let Some(package_dir) = self.packages.get(&package_root) {
            let entrypoint = package_entrypoint(package_dir, &package_root, name)?;
            return Ok(Some(LegacyModule {
                specifier: entrypoint.display().to_string(),
                base_url: Some(package_dir.display().to_string()),
            }));
        }
        let source_cli = self.install_directory.join("apps/cli");
        let mut bases = vec![
            self.profile_directory.clone(),
            self.install_directory.clone(),
            source_cli,
        ];
        if let Some(extra) = &self.extra_base {
            bases.push(extra.clone());
        }
        for base in bases {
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
                "plugin {package_root:?} is not installed: it is neither in this version of DSH ({}) nor in the profile ({}). Add it on the Plugins page.",
                self.install_directory.display(),
                self.profile_directory.display()
            ));
        }
        Ok(None)
    }
}

const LEGACY_PAYLOAD_MATERIALIZER: &str = include_str!("legacy-payload-materializer.mjs");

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
struct MaterializedPayload {
    root: PathBuf,
    packages: Vec<(String, PathBuf, Option<String>)>,
}

fn materialize_legacy_payload(
    install_directory: &Path,
    home: &Path,
    entries: &[String],
) -> Result<Option<MaterializedPayload>> {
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
        "scriptDigest": materializer_digest(),
    });
    if let Some(report) = unchanged_legacy_payload(&output_parent, &config) {
        return legacy_payload_from_report(&report).map(Some);
    }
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
    legacy_payload_from_report(&report).map(Some)
}

/// Read one materializer report (fresh or recorded marker) into the payload
/// the profile resolution consumes.
fn legacy_payload_from_report(report: &serde_json::Value) -> Result<MaterializedPayload> {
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
    let root = report
        .get("root")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| anyhow!("legacy payload materializer report has no root"))?;
    Ok(MaterializedPayload {
        root: PathBuf::from(root),
        packages,
    })
}

/// Digest of the embedded materializer source; a changed script never reuses
/// inputs recorded by another one.
fn materializer_digest() -> String {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    LEGACY_PAYLOAD_MATERIALIZER.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

/// The completed generation's report when every filesystem input the
/// materializer read while computing its generation key is unchanged: same
/// config, same size/mtime/ctime/inode for each read path, and each absent
/// probe still absent. Any doubt returns `None` so the materializer runs.
fn unchanged_legacy_payload(
    output_parent: &Path,
    config: &serde_json::Value,
) -> Option<serde_json::Value> {
    let source = std::fs::read(output_parent.join(".dsh-payload-inputs.json")).ok()?;
    let record: serde_json::Value = serde_json::from_slice(&source).ok()?;
    if record.get("version")?.as_u64()? != 1 || record.get("config")? != config {
        return None;
    }
    for entry in record.get("files")?.as_array()? {
        let [path, fingerprint] = entry.as_array()?.as_slice() else {
            return None;
        };
        let expected = fingerprint
            .as_array()?
            .iter()
            .map(|value| value.as_str())
            .collect::<Option<Vec<_>>>()?;
        let actual = file_fingerprint(Path::new(path.as_str()?))?;
        if expected.len() != actual.len() || expected.iter().zip(&actual).any(|(a, b)| a != b) {
            return None;
        }
    }
    for path in record.get("absent")?.as_array()? {
        match std::fs::metadata(path.as_str()?) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            _ => return None,
        }
    }
    let key = record.get("key")?.as_str()?;
    if key.is_empty() || key.contains(['/', '\\', '.']) {
        return None;
    }
    let marker = std::fs::read(output_parent.join(key).join(".dsh-payload-complete.json")).ok()?;
    let mut report: serde_json::Value = serde_json::from_slice(&marker).ok()?;
    report
        .as_object_mut()?
        .insert("cached".to_owned(), true.into());
    Some(report)
}

/// The `[size, mtimeNs, ctimeNs, ino]` strings Node's bigint `statSync` reports.
#[cfg(unix)]
fn file_fingerprint(path: &Path) -> Option<[String; 4]> {
    use std::os::unix::fs::MetadataExt;
    let metadata = std::fs::metadata(path).ok()?;
    let nanos = |seconds: i64, nanos: i64| {
        (i128::from(seconds) * 1_000_000_000 + i128::from(nanos)).to_string()
    };
    Some([
        metadata.size().to_string(),
        nanos(metadata.mtime(), metadata.mtime_nsec()),
        nanos(metadata.ctime(), metadata.ctime_nsec()),
        metadata.ino().to_string(),
    ])
}

#[cfg(not(unix))]
fn file_fingerprint(_path: &Path) -> Option<[String; 4]> {
    None
}

/// Scan the materialized npm closure for product plugin packages and overlay
/// them into the immutable runtime resolution as installation-scope entries.
/// Only `@deepseek-ai/*` packages need resolution entries; transitive
/// third-party dependencies resolve through Node's real package-local links.
fn overlay_npm_closure(
    resolution: &mut app_boot::RuntimeResolution,
    closure_root: &Path,
) -> Result<()> {
    let scope_dir = closure_root.join("node_modules/@deepseek-ai");
    let mut packages = Vec::new();
    let entries =
        std::fs::read_dir(&scope_dir).with_context(|| format!("read {}", scope_dir.display()))?;
    for entry in entries {
        let entry = entry?;
        let package_dir = entry.path();
        let manifest_path = package_dir.join("package.json");
        if !manifest_path.is_file() {
            continue;
        }
        let manifest: serde_json::Value = serde_json::from_slice(
            &std::fs::read(&manifest_path)
                .with_context(|| format!("read {}", manifest_path.display()))?,
        )
        .with_context(|| format!("parse {}", manifest_path.display()))?;
        let Some(name) = manifest.get("name").and_then(serde_json::Value::as_str) else {
            continue;
        };
        let version = manifest
            .get("version")
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned);
        packages.push((name.to_owned(), package_dir, version));
    }
    let declarer = closure_root.join("node_modules/@deepseek-ai/dsh/package.json");
    overlay_materialized_payload(resolution, &declarer, &packages);
    Ok(())
}

/// Materialize the published npm product closure below the Harness home. The
/// closure install runs once per recorded closure version; concurrent boots
/// serialize on the payload lock and the final tree swaps in atomically.
/// Returns the closure root when the product closure was materialized or
/// already present, `None` when npm is unavailable and no closure exists yet —
/// in which case resolution proceeds and unresolvable plugins fail loud at
/// their own admission boundary with the oracle error.
fn ensure_npm_closure(home: &Path) -> Result<Option<PathBuf>> {
    let version = std::env::var("DSH_NPM_CLOSURE_VERSION")
        .ok()
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "latest".to_owned());
    let output_parent = home.join("legacy-plugin-payload");
    std::fs::create_dir_all(&output_parent)
        .with_context(|| format!("create {}", output_parent.display()))?;
    let closure_root = output_parent.join(format!("npm-closure-{version}"));
    let ready_marker = closure_root.join("node_modules/@deepseek-ai/dsh/package.json");
    if ready_marker.is_file() {
        return Ok(Some(closure_root));
    }
    let _lock = legacy_payload_lock(&output_parent)?;
    if ready_marker.is_file() {
        return Ok(Some(closure_root));
    }
    let npm = std::env::var_os("DSH_NPM_EXECUTABLE")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("npm"));
    let staging = output_parent.join(format!(".npm-closure-staging-{version}"));
    if staging.exists() {
        std::fs::remove_dir_all(&staging)
            .with_context(|| format!("remove stale {}", staging.display()))?;
    }
    std::fs::create_dir_all(&staging).with_context(|| format!("create {}", staging.display()))?;
    tracing::info!(
        version = version.as_str(),
        "profile boot: materializing npm product closure"
    );
    let output = Command::new(&npm)
        .arg("install")
        .arg("--prefix")
        .arg(&staging)
        .arg(format!("@deepseek-ai/dsh@{version}"))
        .arg("--no-audit")
        .arg("--no-fund")
        .arg("--loglevel=error")
        .arg("--ignore-scripts")
        .output()
        .with_context(|| format!("spawn {}", npm.display()))?;
    if !output.status.success() {
        let _ = std::fs::remove_dir_all(&staging);
        if closure_root.exists() {
            return Ok(Some(closure_root));
        }
        return Err(anyhow!(
            "npm product closure materialization failed: {}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    if closure_root.exists() {
        std::fs::remove_dir_all(&closure_root)
            .with_context(|| format!("remove {}", closure_root.display()))?;
    }
    std::fs::rename(&staging, &closure_root)
        .with_context(|| format!("rename {} to {}", staging.display(), closure_root.display()))?;
    tracing::info!("profile boot: npm product closure materialized");
    Ok(Some(closure_root))
}

fn collect_admitted_legacy_names(
    values: &[serde_json::Value],
    registry: &Registry,
    output: &mut BTreeSet<String>,
) {
    fn walk(value: &serde_json::Value, registry: &Registry, output: &mut BTreeSet<String>) {
        match value {
            serde_json::Value::Array(items) => {
                for item in items {
                    walk(item, registry, output);
                }
            }
            serde_json::Value::Object(object) => {
                if let Some(name) = object.get("name").and_then(serde_json::Value::as_str)
                    && app_boot::legacy_admission(name).is_some()
                    && !registry.has_native(name)
                {
                    output.insert(name.to_owned());
                }
                for child in object.values() {
                    walk(child, registry, output);
                }
            }
            _ => {}
        }
    }
    for value in values {
        walk(value, registry, output);
    }
}

#[doc(hidden)]
pub fn overlay_materialized_payload(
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

const DSH_TOOLS_LENIENT_SHIM: &str = r##"// Compatibility shim for legacy market plugins: strict defineTool stays the
// default; only schemas object nodes that omit additionalProperties are retried
// as explicit open objects.
import * as real from __REAL_DSH_TOOLS_URL_JSON__;
export * from __REAL_DSH_TOOLS_URL_JSON__;

const strictDefineTool = real.defineTool;

function isRecord(value) {
  return value !== null && typeof value === 'object' && !Array.isArray(value);
}

function scanValueSchema(node, seen) {
  if (!isRecord(node) || seen.has(node)) return false;
  seen.add(node);
  if (Object.hasOwn(node, 'additionalProperties') && typeof node.additionalProperties !== 'boolean') return true;
  if (isRecord(node.properties) && scanParameters(node.properties, seen)) return true;
  if (scanValueSchema(node.items, seen)) return true;
  return Array.isArray(node.oneOf) && node.oneOf.some((branch) => scanValueSchema(branch, seen));
}

function scanParameters(parameters, seen = new Set()) {
  if (!isRecord(parameters)) return false;
  return Object.values(parameters).some((property) => scanValueSchema(property, seen));
}

function hasExplicitNonBooleanAdditionalProperties(options) {
  return scanParameters(options?.parameters) || scanValueSchema(options?.output?.schema, new Set());
}

function patchValueSchema(node, cache) {
  if (!isRecord(node)) return node;
  if (cache.has(node)) return cache.get(node);
  const copy = { ...node };
  cache.set(node, copy);
  if (copy.type === 'object' && !Object.hasOwn(copy, 'additionalProperties')) {
    copy.additionalProperties = true;
  }
  if (isRecord(copy.properties)) copy.properties = patchParameters(copy.properties, cache);
  if (isRecord(copy.items)) copy.items = patchValueSchema(copy.items, cache);
  if (Array.isArray(copy.oneOf)) copy.oneOf = copy.oneOf.map((branch) => patchValueSchema(branch, cache));
  return copy;
}

function patchParameters(parameters, cache = new Map()) {
  if (!isRecord(parameters)) return parameters;
  const copy = { ...parameters };
  for (const [key, property] of Object.entries(copy)) {
    copy[key] = patchValueSchema(property, cache);
  }
  return copy;
}

function omittedAdditionalPropertiesFailure(error) {
  return typeof error?.message === 'string'
    && error.message.startsWith('unsupported JSON schema:')
    && error.message.includes('.additionalProperties must be explicitly true or false');
}

export function defineTool(options) {
  try {
    return strictDefineTool(options);
  } catch (error) {
    if (!omittedAdditionalPropertiesFailure(error) || hasExplicitNonBooleanAdditionalProperties(options)) {
      throw error;
    }
    const cache = new Map();
    const relaxed = {
      ...options,
      parameters: patchParameters(options?.parameters, cache),
      output: isRecord(options?.output)
        ? { ...options.output, schema: patchValueSchema(options.output.schema, cache) }
        : options?.output,
    };
    return strictDefineTool(relaxed);
  }
}
"##;

fn write_dsh_tools_lenient_shim(
    home: &Path,
    resolution: &app_boot::RuntimeResolution,
) -> Result<Option<PathBuf>> {
    let Some(entry) = resolution
        .entries
        .iter()
        .find(|entry| entry.name == "@deepseek-ai/dsh-tools")
    else {
        return Ok(None);
    };
    let target = package_entrypoint(
        &entry.package_dir,
        "@deepseek-ai/dsh-tools",
        "@deepseek-ai/dsh-tools",
    )?;
    let real_url = serde_json::to_string(&file_url(&target))?;
    let source = DSH_TOOLS_LENIENT_SHIM.replace("__REAL_DSH_TOOLS_URL_JSON__", &real_url);
    let path = home.join("legacy-dsh-tools-lenient.mjs");
    std::fs::write(&path, source).with_context(|| format!("write {}", path.display()))?;
    Ok(Some(path))
}

#[doc(hidden)]
pub fn write_resolution_loader(
    home: &Path,
    resolution: &app_boot::RuntimeResolution,
) -> Result<PathBuf> {
    let tools_shim = write_dsh_tools_lenient_shim(home, resolution)?;
    let tools_shim_url = tools_shim
        .as_ref()
        .map(|path| file_url(path))
        .unwrap_or_default();
    let tools_shim_url_json = serde_json::to_string(&tools_shim_url)?;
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
    let blocked = resolution.profile_dir.as_deref().map(app_boot::startup_links::unavailable).unwrap_or_default();
    let blocked_paths = resolution.profile_dir.as_deref().map(app_boot::startup_links::unavailable_paths).unwrap_or_default();
    let resolution_json = serde_json::to_string(&serde_json::json!({
        "profilesDir": resolution.profiles_dir.to_string_lossy(),
        "profileDir": resolution.profile_dir.as_ref().map(|path| path.to_string_lossy()),
        "localPackageNames": resolution.local_package_names,
        "blockedLocalNames": blocked,
        "blockedPaths": blocked_paths,
        "entries": entries,
        "linkedRoots": resolution.linked_roots.iter().map(|root| serde_json::json!({
            "name": root.name,
            "realPath": root.real_path.to_string_lossy(),
        })).collect::<Vec<_>>(),
    }))?;
    let source = r#"import { createRequire, registerHooks } from 'node:module';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { dirname, join, resolve as absolute, sep } from 'node:path';
import { existsSync, readFileSync, realpathSync, statSync } from 'node:fs';

const runtimeResolution = __RUNTIME_RESOLUTION_JSON__;
const dshToolsLenientUrl = __DSH_TOOLS_LENIENT_URL_JSON__;
const packages = new Map(Object.entries(runtimeResolution.entries));
const localPackageNames = new Set(runtimeResolution.localPackageNames);
const blockedLocalNames = new Set(runtimeResolution.blockedLocalNames);
const blockedPaths = runtimeResolution.blockedPaths;
const requires = new Map();
const manifests = new Map();
const realPaths = new Map();
const resolving = new Set();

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

// Every import asks for the real path of its importer and of the profile
// folders. A path that does not exist yet is asked again.
function canonical(path) {
  const known = realPaths.get(path);
  if (known !== undefined) return known;
  try {
    const real = realpathSync(path);
    realPaths.set(path, real);
    return real;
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

function interceptionResolution(specifier, entry, commonJs) {
  const dir = entry.packageDir;
  if (!commonJs) {
    try {
      const resolved = resolveAsEsm(specifier, dir);
      if (resolved) return { url: pathToFileURL(resolved).href, shortCircuit: true };
    } catch {}
  }
  const key = JSON.stringify([dir, specifier]);
  if (resolving.has(key)) return undefined;
  resolving.add(key);
  try {
    let req = requires.get(dir);
    if (!req) {
      req = createRequire(join(dir, 'package.json'));
      requires.set(dir, req);
    }
    const resolved = req.resolve(specifier);
    if (existsSync(resolved)) return { url: pathToFileURL(resolved).href, shortCircuit: true };
  } catch {
  } finally {
    resolving.delete(key);
  }
  return undefined;
}

function linkedRootInterception(specifier, parent, commonJs) {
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
          return interceptionResolution(specifier, entry, commonJs);
        }
      } catch {}
    }
    if (localPackageCandidate(searchPath, name)) return undefined;
  }
  return undefined;
}

function resolve(specifier, context, nextResolve) {
  if (!isBare(specifier)) {
    if (blockedPaths.length) rejectBlockedPath(specifier, context.parentURL);
    return nextResolve(specifier, context);
  }
  const parent = parentFile(context.parentURL);
  if (!parent) return nextResolve(specifier, context);
  const name = packageRoot(specifier);
  const commonJs = context.conditions.includes('require');
  const layer = profileLayer(parent);
  if (layer) {
    if (layer.active && blockedLocalNames.has(name)) refuseBlockedPackage();
    if (selfReferenceName(parent) === name) return nextResolve(specifier, context);
    if (layer.active && localPackageNames.has(name)) return nextResolve(specifier, context);
    if (hasLocalProfileCandidate(specifier, parent, layer)) return nextResolve(specifier, context);
    const entry = packages.get(name);
    if (entry && (entry.scope === 'installation' || layer.active)) {
      if (specifier === '@deepseek-ai/dsh-tools' && entry.scope === 'installation' && dshToolsLenientUrl) {
        return { url: dshToolsLenientUrl, shortCircuit: true };
      }
      const resolved = interceptionResolution(specifier, entry, commonJs);
      if (resolved) return resolved;
    }
    return nextResolve(specifier, context);
  }
  const linked = linkedRootInterception(specifier, parent, commonJs);
  if (linked) return linked;
  return nextResolve(specifier, context);
}
function refuseBlockedPackage() {
  throw Object.assign(new Error("Couldn't read a linked package at startup; restart DSH to try again."),
    {code: 'ERR_MODULE_NOT_FOUND'});
}
function rejectBlockedPath(specifier, parentURL) {
  let file;
  if (specifier.startsWith('file:')) {
    file = parentFile(specifier);
  } else if (specifier.startsWith('/')) {
    file = absolute(specifier);
  } else if (specifier.startsWith('.')) {
    const parent = parentFile(parentURL);
    if (parent) file = absolute(dirname(parent), specifier);
  }
  if (file && blockedPaths.some((root) => file === root || file.startsWith(trailing(root)))) refuseBlockedPackage();
}
registerHooks({ resolve });
"#.replace("__RUNTIME_RESOLUTION_JSON__", &resolution_json)
        .replace("__DSH_TOOLS_LENIENT_URL_JSON__", &tools_shim_url_json);
    let path = home.join("legacy-runtime-resolution-loader.mjs");
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).with_context(|| format!("create {}", parent.display()))?;
    }
    std::fs::write(&path, source).with_context(|| format!("write {}", path.display()))?;
    Ok(path)
}

fn bridge_config_with_loader(loader: Option<&Path>) -> NodeJsBridgeConfig {
    let mut config = NodeJsBridgeConfig::default();
    if let Some(node) = std::env::var_os("DSH_NODE_EXECUTABLE").filter(|value| !value.is_empty()) {
        config.node_bin = PathBuf::from(node);
    }
    if let Some(loader) = loader {
        config.node_args.push("--import".into());
        config.node_args.push(loader.to_string_lossy().into_owned());
    }
    config
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A completed generation plus the inputs record the materializer writes.
    #[cfg(unix)]
    fn recorded_generation(root: &Path) -> (PathBuf, serde_json::Value, PathBuf, PathBuf, PathBuf) {
        let source = root.join("source");
        let output = root.join("payload");
        std::fs::create_dir_all(source.join("src")).unwrap();
        std::fs::create_dir_all(output.join("k1")).unwrap();
        let file = source.join("src/index.ts");
        std::fs::write(&file, "export {}").unwrap();
        let absent = source.join("src/index.tsx");
        let directory = source.join("src");
        std::fs::write(
            output.join("k1/.dsh-payload-complete.json"),
            r#"{"key":"k1","root":"/payload/k1","packages":[],"missing":[]}"#,
        )
        .unwrap();
        let config = serde_json::json!({
            "sourceRoot": source,
            "entries": ["@deepseek-ai/dsh-a"],
            "scriptDigest": materializer_digest(),
        });
        let fingerprint = |path: &Path| serde_json::json!([path, file_fingerprint(path).unwrap()]);
        std::fs::write(
            output.join(".dsh-payload-inputs.json"),
            serde_json::to_vec(&serde_json::json!({
                "version": 1,
                "config": config,
                "key": "k1",
                "files": [fingerprint(&file), fingerprint(&directory)],
                "absent": [absent],
            }))
            .unwrap(),
        )
        .unwrap();
        (output, config, file, absent, directory)
    }

    #[cfg(unix)]
    #[test]
    fn unchanged_inputs_reuse_the_completed_generation() {
        let root = tempfile::tempdir().unwrap();
        let (output, config, ..) = recorded_generation(root.path());
        let report = unchanged_legacy_payload(&output, &config).expect("inputs unchanged");
        assert_eq!(report["key"], "k1");
        assert_eq!(report["cached"], true);
        assert_eq!(
            legacy_payload_from_report(&report).unwrap().root,
            PathBuf::from("/payload/k1")
        );
    }

    #[cfg(unix)]
    #[test]
    fn any_changed_input_runs_the_materializer() {
        let changed_file = tempfile::tempdir().unwrap();
        let (output, config, file, ..) = recorded_generation(changed_file.path());
        std::fs::write(&file, "export { changed }").unwrap();
        assert!(unchanged_legacy_payload(&output, &config).is_none());

        let appeared = tempfile::tempdir().unwrap();
        let (output, config, _, absent, _) = recorded_generation(appeared.path());
        std::fs::write(&absent, "export {}").unwrap();
        assert!(unchanged_legacy_payload(&output, &config).is_none());

        let new_entry = tempfile::tempdir().unwrap();
        let (output, config, _, _, directory) = recorded_generation(new_entry.path());
        std::thread::sleep(Duration::from_millis(5));
        std::fs::create_dir(directory.join("feature")).unwrap();
        assert!(unchanged_legacy_payload(&output, &config).is_none());

        let other_config = tempfile::tempdir().unwrap();
        let (output, mut config, ..) = recorded_generation(other_config.path());
        config["entries"] = serde_json::json!(["@deepseek-ai/dsh-b"]);
        assert!(unchanged_legacy_payload(&output, &config).is_none());
        config["entries"] = serde_json::json!(["@deepseek-ai/dsh-a"]);
        config["scriptDigest"] = serde_json::json!("another script");
        assert!(unchanged_legacy_payload(&output, &config).is_none());

        let no_marker = tempfile::tempdir().unwrap();
        let (output, config, ..) = recorded_generation(no_marker.path());
        std::fs::remove_file(output.join("k1/.dsh-payload-complete.json")).unwrap();
        assert!(unchanged_legacy_payload(&output, &config).is_none());
    }

    #[test]
    fn plugins_see_the_start_arguments_of_the_original() {
        let root = tempfile::tempdir().unwrap();
        let resources = root.path().canonicalize().unwrap();
        let profile = Path::new("/profiles/desktop");
        let put = |file: &str| {
            let file = resources.join(file);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, "").unwrap();
            file.display().to_string()
        };
        let at = |place: &str| resources.join(place).display().to_string();
        assert!(host_program(&resources, profile).is_none());

        let entry = put("node_modules/@deepseek-ai/dsh-desktop-host/lib/index.js");
        let program = host_program(&resources, profile).unwrap();
        assert_eq!(program.arguments, [entry, resources.display().to_string(), "/profiles/desktop".into()]);
        assert_eq!(program.resources, None);

        let entry = put("app.asar/dsh/node_modules/@deepseek-ai/dsh-desktop-host/lib/index.js");
        let pnpm = put("runtime/primary-runtime/dependencies/pnpm/bin/pnpm.cjs");
        let program = host_program(&resources, profile).unwrap();
        assert_eq!(
            program.arguments,
            [entry, at("app.asar/dsh"), "/profiles/desktop".into(), at("runtime/primary-runtime"), pnpm, at("runtime/bin")]
        );
        assert_eq!(program.resources, Some(resources.display().to_string()));
    }

    #[test]
    fn an_installed_first_party_plugin_needs_no_list() {
        let root = tempfile::tempdir().unwrap();
        let package = root.path().join("node_modules/@deepseek-ai/dsh-added-later");
        std::fs::create_dir_all(&package).unwrap();
        std::fs::write(package.join("package.json"), "{}").unwrap();
        let resolver = RuntimeLegacyResolver {
            install_directory: root.path().join("application"),
            profile_directory: root.path().to_path_buf(),
            extra_base: None,
            packages: HashMap::new(),
        };
        let found = resolver.resolve("added", "@deepseek-ai/dsh-added-later").unwrap().unwrap();
        assert_eq!(found.specifier, "@deepseek-ai/dsh-added-later");
        assert_eq!(found.base_url, Some(root.path().display().to_string()));
        let missing = resolver.resolve("gone", "@deepseek-ai/dsh-gone").unwrap_err();
        assert!(missing.to_string().contains("is not installed"), "{missing}");
    }

    #[test]
    fn native_factories_keep_rows_out_of_the_legacy_payload() {
        struct Native;
        impl app_boot::NativeFactory for Native {
            fn required_services(&self) -> &[String] {
                &[]
            }

            fn create(&self, _config: serde_json::Value) -> Result<Arc<dyn dsh_cordis::Plugin>> {
                unimplemented!("the collection test never activates the row")
            }
        }

        let mut registry = Registry::default();
        registry
            .register(
                "@deepseek-ai/dsh-client-ui-model-selection",
                Arc::new(Native),
            )
            .unwrap();
        let rows = serde_json::json!([
            { "name": "@deepseek-ai/dsh-client-ui-model-selection" },
            { "name": "@deepseek-ai/dsh-client-ui-plugin-manager" },
        ]);
        let mut names = BTreeSet::new();
        collect_admitted_legacy_names(rows.as_array().unwrap(), &registry, &mut names);
        assert_eq!(
            names.into_iter().collect::<Vec<_>>(),
            vec!["@deepseek-ai/dsh-client-ui-plugin-manager".to_owned()]
        );
    }

    #[test]
    fn resolution_loader_writes_the_lenient_tools_shim() {
        let root = tempfile::tempdir().unwrap();
        let package = root.path().join("dsh-tools");
        std::fs::create_dir_all(package.join("lib")).unwrap();
        std::fs::write(
            package.join("package.json"),
            r#"{"name":"@deepseek-ai/dsh-tools","exports":{".":"./lib/index.js"}}"#,
        )
        .unwrap();
        std::fs::write(package.join("lib/index.js"), "export {}").unwrap();
        let resolution = app_boot::RuntimeResolution {
            profiles_dir: root.path().join("profiles"),
            profile_dir: Some(root.path().join("profiles/desktop")),
            local_package_names: Vec::new(),
            entries: vec![app_boot::RuntimeResolutionEntry {
                name: "@deepseek-ai/dsh-tools".to_owned(),
                package_dir: package,
                version: None,
                declarer: root.path().join("package.json"),
                scope: app_boot::profile::RuntimeResolutionScope::Installation,
            }],
            linked_roots: Vec::new(),
        };
        let loader = write_resolution_loader(root.path(), &resolution).unwrap();
        let shim = root.path().join("legacy-dsh-tools-lenient.mjs");
        let shim_source = std::fs::read_to_string(&shim).unwrap();
        assert!(shim_source.contains("strictDefineTool"));
        assert!(shim_source.contains("copy.additionalProperties = true"));
        assert!(shim_source.contains("lib/index.js"));
        let loader_source = std::fs::read_to_string(loader).unwrap();
        assert!(loader_source.contains("specifier === '@deepseek-ai/dsh-tools'"));
        assert!(!loader_source.contains("__DSH_TOOLS_LENIENT_URL_JSON__"));
    }

    #[test]
    fn package_entrypoint_uses_exact_runtime_exports() {
        let root = tempfile::tempdir().unwrap();
        let package = root.path().join("package");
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

    #[test]
    fn profile_expressions_anchor_at_the_profile_directory() {
        let anchor = profile_eval_anchor(Path::new("/h/profiles/desktop"));
        assert_eq!(anchor, PathBuf::from("/h/profiles/desktop/"));
        assert!(anchor.to_string_lossy().ends_with('/'));
        assert_eq!(
            profile_eval_anchor(Path::new("/h/profiles/desktop/")),
            PathBuf::from("/h/profiles/desktop/")
        );
    }

    #[test]
    fn lazy_scan_defaults_on_and_has_an_off_gate() {
        assert!(lazy_scan_enabled(None));
        assert!(lazy_scan_enabled(Some("on")));
        assert!(!lazy_scan_enabled(Some("off")));
        assert!(!lazy_scan_enabled(Some("0")));
        assert!(!lazy_scan_enabled(Some("false")));
    }
}
