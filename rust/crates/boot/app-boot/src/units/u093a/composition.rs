use dsh_cordis::js_bridge::stringify_entry_yaml;
use dsh_prelude::{
    anyhow::{Context, Result, anyhow, bail, ensure},
    serde_json::{self, Value, json},
    uuid::Uuid,
};
use dsh_vendor_include::units::u102a::compose::EntryOwner;
use dsh_vendor_include::units::u102a::{self as include, ComposedEntries};
use std::{
    collections::BTreeSet,
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
};

pub const PATCH_FILENAME: &str = "cordis.patch.yml";
const MANIFEST: &str = "package.json";
/// Loader row that exports the desktop app's product usage events.
const PRODUCT_USAGE_ROW_ID: &str = "desktop-product-telemetry";
const PATCH_TEMPLATE: &str = "# Your patch layer for this dsh profile, applied after every bundle layer:\n# a top-level YAML array of loader patch entries (id-targeted config\n# overrides, disables, and insert lists; `!!js` expressions allowed).\n[]\n";
const PNPM_WORKSPACE: &str = "packages:\n  - .\n\nnodeLinker: hoisted\nautoInstallPeers: false\n";

use dsh_bundle_acp_app::units::u103a as acp;
use dsh_bundle_base::units::u100a as base;
use dsh_bundle_headless::units::u103a as headless;
use dsh_bundle_sdk_app::units::u100b as sdk;
use dsh_bundle_sdk_minimal::units::u100b as minimal;
use dsh_bundle_web_app::units::u099c as web;
use dsh_experimental_plugin_market_bundle::units::u070a as plugin_market;

pub fn template(name: &str) -> Option<&'static [&'static str]> {
    match name {
        "acp" => Some(&[base::NAME, acp::NAME]),
        "web" => Some(&[base::NAME, web::NAME]),
        "headless" => Some(&[base::NAME, headless::NAME]),
        "sdk" => Some(&[base::NAME, sdk::NAME]),
        "sdk-minimal" => Some(&[minimal::NAME]),
        _ => None,
    }
}

/// Patch files compiled into the native executable for one first-party bundle.
pub fn embedded_bundle_patches(name: &str) -> Option<&'static [(&'static str, &'static str)]> {
    match name {
        acp::NAME => Some(acp::PATCHES),
        base::NAME => Some(base::PATCHES),
        headless::NAME => Some(headless::PATCHES),
        sdk::NAME => Some(sdk::PATCHES),
        minimal::NAME => Some(minimal::PATCHES),
        web::NAME => Some(web::PATCHES),
        plugin_market::NAME => Some(plugin_market::PATCHES),
        // The switch of the live Office preview. DSH draws it itself, so the
        // package's own rows must not start.
        "@deepseek-ai/dsh-office-frame-forwarding-bundle" => Some(&[("cordis.patch.yml", "[]\n")]),
        _ => None,
    }
}

pub fn resolve_home(
    explicit: Option<&str>,
    inherited: Option<&str>,
    user_home: &Path,
) -> io::Result<PathBuf> {
    let home = explicit
        .or_else(|| inherited.filter(|value| !value.trim().is_empty()))
        .unwrap_or("~/.dsh");
    let path = if home == "~" {
        user_home.to_owned()
    } else if let Some(suffix) = home.strip_prefix("~/").or_else(|| home.strip_prefix("~\\")) {
        user_home.join(suffix)
    } else {
        home.into()
    };
    std::path::absolute(path)
}

pub fn profile_directory(home: &Path, name: &str) -> Result<PathBuf> {
    ensure!(
        !name.is_empty()
            && !matches!(name, "." | ".." | "node_modules")
            && !name.contains(['/', '\\', '\0']),
        "dsh: invalid profile name {name:?}"
    );
    Ok(home.join("profiles").join(name))
}

fn create_if_missing(destination: &Path, bytes: &[u8]) -> io::Result<()> {
    if destination.try_exists()? {
        return Ok(());
    }
    let temporary = destination.with_file_name(format!(".dsh-init-{}", Uuid::new_v4()));
    let result = (|| {
        let mut file = File::create_new(&temporary)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        match fs::hard_link(&temporary, destination) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(()),
            Err(error) => Err(error),
        }
    })();
    let _ = fs::remove_file(temporary);
    result
}

pub fn init_profile(directory: &Path, name: &str, bundles: &[&str]) -> Result<()> {
    fs::create_dir_all(directory)?;
    let manifest = json!({
        "name": format!("dsh-profile-{name}"),
        "private": true,
        "dependencies": {},
        "dsh": {"profile": {"bundles": bundles}}
    });
    let bytes = format!("{}\n", serde_json::to_string_pretty(&manifest)?);
    create_if_missing(&directory.join(MANIFEST), bytes.as_bytes())?;
    create_if_missing(&directory.join(PATCH_FILENAME), PATCH_TEMPLATE.as_bytes())?;
    create_if_missing(
        &directory.join("pnpm-workspace.yaml"),
        PNPM_WORKSPACE.as_bytes(),
    )?;
    Ok(())
}

#[derive(Debug, Clone, Copy)]
pub struct Platform<'a> {
    pub node_name: &'a str,
    pub is_wsl: bool,
}

impl Platform<'static> {
    pub fn current() -> Self {
        let node_name = match std::env::consts::OS {
            "macos" => "darwin",
            "windows" => "win32",
            "solaris" | "illumos" => "sunos",
            other => other,
        };
        let is_wsl = node_name == "linux"
            && (std::env::var_os("WSL_DISTRO_NAME").is_some_and(|v| !v.is_empty())
                || fs::read_to_string("/proc/sys/kernel/osrelease")
                    .is_ok_and(|v| v.to_ascii_lowercase().contains("microsoft")));
        Self { node_name, is_wsl }
    }
}

impl Platform<'_> {
    fn admit(self, field: Option<&Value>) -> Result<()> {
        let Some(field) = field else {
            return Ok(());
        };
        let names = string_array(field)
            .filter(|names| {
                !names.is_empty()
                    && names.iter().all(|name| {
                        matches!(
                            *name,
                            "aix"
                                | "android"
                                | "darwin"
                                | "freebsd"
                                | "haiku"
                                | "linux"
                                | "openbsd"
                                | "sunos"
                                | "win32"
                                | "cygwin"
                                | "netbsd"
                                | "wsl"
                        )
                    })
            })
            .ok_or_else(|| {
                anyhow!(
                    "dsh.bundle.platforms must be a nonempty list of Node platform names or wsl"
                )
            })?;
        ensure!(
            names.contains(&self.node_name) || (self.is_wsl && names.contains(&"wsl")),
            "Bundle supports Host platforms {}; the DSH Host is running {}",
            names.join(", "),
            self.node_name
        );
        Ok(())
    }
}

pub trait BundleAdmission {
    fn admit_bundle(&self, manifest: &Value) -> Result<()>;
}

/// Oracle `loadProfileDirectory` version gate: a bundle whose declared dsh
/// requirements exclude the running runtime is refused unless the profile's
/// compatibility file grants its exact version an exemption.
pub struct CompatibilityAdmission {
    /// Profile directory whose compatibility file holds the exemptions.
    pub profile_dir: PathBuf,
    /// Runtime version the requirements are evaluated against.
    pub runtime_version: String,
}

impl CompatibilityAdmission {
    /// Admission for `profile_dir` against the current dsh runtime version.
    ///
    /// @param profile_dir - the profile directory being composed.
    /// @returns the admission reading that profile's exemptions on each check.
    pub fn for_profile(profile_dir: PathBuf) -> Self {
        Self {
            profile_dir,
            runtime_version: super::compatibility::dsh_runtime_version(),
        }
    }
}

impl BundleAdmission for CompatibilityAdmission {
    fn admit_bundle(&self, manifest: &Value) -> Result<()> {
        let exemptions = super::compatibility::read_profile_version_exemptions(&self.profile_dir);
        let issue = super::compatibility::evaluate_plugin_compatibility(
            manifest,
            &exemptions,
            &self.runtime_version,
        )
        .map_err(|error| anyhow!(error))?;
        match issue.filter(|issue| !issue.exempted) {
            Some(issue) => bail!(super::compatibility::plugin_compatibility_warning(&issue)),
            None => Ok(()),
        }
    }
}

pub struct ComposeProfile<'a> {
    pub name: &'a str,
    pub home: &'a Path,
    pub install_directory: &'a Path,
    pub cwd: &'a Path,
    pub overlays: &'a [PathBuf],
    pub default_only: bool,
    pub platform: Platform<'a>,
    pub admission: Option<&'a dyn BundleAdmission>,
}

pub struct ProfileLayer {
    pub label: String,
    pub paths: Vec<PathBuf>,
    pub patches: Vec<Value>,
}

#[derive(Debug)]
pub struct SkippedBundle {
    pub package_name: String,
    pub reason: String,
}

pub struct Composition {
    pub name: String,
    pub directory: PathBuf,
    pub tree: ComposedEntries,
    pub layers: Vec<ProfileLayer>,
    pub warnings: Vec<String>,
    pub skipped_bundles: Vec<SkippedBundle>,
}

impl Composition {
    /// Render parsed YAML with expression source and contiguous source comments.
    pub fn dump(&self) -> String {
        let root = self.directory.join("cordis.yml");
        let labels: Vec<_> = self
            .layers
            .iter()
            .flat_map(|layer| std::iter::repeat_n(layer.label.as_str(), layer.patches.len()))
            .collect();
        let mut out = String::new();
        let mut previous = None;
        for row in &self.tree.entries {
            let id = row["id"].as_str().expect("composed entry id");
            let origin = match self.tree.entry_owner(id) {
                EntryOwner::File => root.to_string_lossy().into_owned(),
                EntryOwner::Insert(index)
                | EntryOwner::GroupConfig(index)
                | EntryOwner::Patch(index) => labels[index].to_owned(),
            };
            let applied = row
                .as_object()
                .expect("composed entry")
                .keys()
                .filter_map(|key| match self.tree.key_owner(id, key) {
                    EntryOwner::Patch(index) if labels[index] != origin => Some(index),
                    _ => None,
                })
                .collect::<BTreeSet<_>>();
            let mut names = Vec::new();
            for index in applied {
                let name = labels[index];
                if !names.contains(&name) {
                    names.push(name);
                }
            }
            let label = if names.is_empty() {
                origin
            } else {
                format!("{origin}, patched by {}", names.join(", "))
            };
            if previous.as_ref() != Some(&label) {
                if !out.is_empty() {
                    out.push('\n');
                }
                out.push_str("# == ");
                out.push_str(&label.replace(['\r', '\n'], " "));
                out.push('\n');
                previous = Some(label);
            }
            out.push_str(&stringify_entry_yaml(&json!([row])));
        }
        if out.is_empty() {
            format!("# == {}\n[]\n", root.display())
        } else {
            out
        }
    }
}

fn string_array(value: &Value) -> Option<Vec<&str>> {
    value.as_array()?.iter().map(Value::as_str).collect()
}

fn read_manifest(directory: &Path) -> Result<Value> {
    let path = directory.join(MANIFEST);
    let content = fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
    let value: Value =
        serde_json::from_str(&content).with_context(|| format!("parse {}", path.display()))?;
    ensure!(
        value.is_object(),
        "{} must contain a package object",
        path.display()
    );
    Ok(value)
}

fn search_package(anchor: &Path, name: &str) -> Option<PathBuf> {
    anchor
        .ancestors()
        .filter(|parent| parent.file_name().is_none_or(|name| name != "node_modules"))
        .map(|base| base.join("node_modules").join(name))
        .find(|candidate| !super::startup_links::unreadable_path(candidate) && candidate.join(MANIFEST).is_file())
}

fn valid_package_name(name: &str) -> bool {
    let valid = |part: &str| {
        !part.is_empty()
            && part != "."
            && part != ".."
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-._~".contains(&b))
    };
    if let Some(scoped) = name.strip_prefix('@') {
        scoped
            .split_once('/')
            .is_some_and(|(scope, name)| valid(scope) && valid(name))
    } else {
        valid(name)
    }
}

fn bundle_layer(
    options: &ComposeProfile<'_>,
    directory: &Path,
    name: &str,
) -> Result<ProfileLayer> {
    let mut layer = ProfileLayer {
        label: name.to_owned(),
        paths: Vec::new(),
        patches: Vec::new(),
    };
    if let Some(data) = embedded_bundle_patches(name) {
        for (file, content) in data {
            let path = options.install_directory.join(name).join(file);
            layer.patches.extend(include::parse_patch(content, &path)?);
            layer.paths.push(path);
        }
        return Ok(layer);
    }
    ensure!(
        valid_package_name(name),
        "invalid bundle package name {name:?}"
    );
    ensure!(!super::startup_links::unreadable(directory, name), "{}", super::startup_links::UNREADABLE_LINK);
    // Oracle `resolveBundleDir` anchors Node resolution at the installation
    // anchor file — the packaged `node_modules/@deepseek-ai/dsh` manifest or
    // the source checkout's `apps/cli` manifest — so installation dependencies
    // nested under the owning application package resolve before the
    // installation root. Anchoring at the bare install directory misses
    // application-nested `node_modules` such as `apps/cli/node_modules`.
    let anchor_dir = ["node_modules/@deepseek-ai/dsh", "apps/cli"]
        .iter()
        .map(|relative| options.install_directory.join(relative))
        .find(|candidate| candidate.join(MANIFEST).is_file())
        .unwrap_or_else(|| options.install_directory.to_path_buf());
    let package = search_package(&anchor_dir, name)
        .or_else(|| search_package(directory, name))
        .ok_or_else(|| {
            anyhow!(
                "cannot resolve profile bundle {name:?} from the dsh installation or {}",
                directory.display()
            )
        })?;
    let manifest = read_manifest(&package)?;
    let bundle = &manifest["dsh"]["bundle"];
    ensure!(
        bundle.is_object(),
        "profile bundle {name:?} declares no dsh.bundle in its package.json"
    );
    options.platform.admit(bundle.get("platforms"))?;
    if let Some(admission) = options.admission {
        admission.admit_bundle(&manifest)?;
    }
    let paths = if let Some(file) = bundle["patch"].as_str() {
        vec![file]
    } else {
        string_array(&bundle["patch"]).ok_or_else(|| {
            anyhow!("dsh.bundle.patch must be a file path or a list of file paths")
        })?
    };
    for file in paths {
        let path = package.join(file);
        layer.patches.extend(include::read_patch(&path, false)?);
        layer.paths.push(path);
    }
    Ok(layer)
}

fn push_file_layer(layers: &mut Vec<ProfileLayer>, path: PathBuf, optional: bool) -> Result<()> {
    if optional && !path.try_exists()? {
        return Ok(());
    }
    layers.push(ProfileLayer {
        label: path.display().to_string(),
        patches: include::read_patch(&path, false)?,
        paths: vec![path],
    });
    Ok(())
}

/// Disables the rows that would report to DeepSeek without the person's consent.
///
/// * `telemetry_disabled` — the launch-time `DSH_TELEMETRY_DISABLED` value. Any non-empty value,
///   `0` and `false` included, disables the row that uploads a chat's log with its feedback.
///
/// The product usage reporter is always disabled: DSH sends no usage events.
pub fn keep_reports_off(entries: &mut [Value], telemetry_disabled: Option<&str>) {
    let telemetry_off = telemetry_disabled.is_some_and(|value| !value.is_empty());
    for row in entries {
        let off = match row["id"].as_str() {
            Some(crate::units::u093b::TELEMETRY_ROW_ID) => telemetry_off,
            Some(PRODUCT_USAGE_ROW_ID) => true,
            _ => false,
        };
        if off {
            row["disabled"] = Value::Bool(true);
        }
    }
}

pub fn compose_profile(options: ComposeProfile<'_>) -> Result<Composition> {
    let directory = profile_directory(options.home, options.name)?;
    if !directory.join(MANIFEST).try_exists()? {
        let Some(bundles) = template(options.name) else {
            bail!(
                "dsh: profile {:?} does not exist; create it with 'dsh plugin --profile {} add <package>'",
                options.name,
                options.name
            );
        };
        init_profile(&directory, options.name, bundles)?;
    }
    let manifest = read_manifest(&directory)?;
    let bundles = &manifest["dsh"]["profile"]["bundles"];
    let bundles = if bundles.is_null() {
        Vec::new()
    } else {
        string_array(bundles)
            .ok_or_else(|| anyhow!("dsh.profile.bundles must be a list of package names"))?
    };
    let mut layers = Vec::new();
    let mut skipped_bundles = Vec::new();
    for name in bundles {
        match bundle_layer(&options, &directory, name) {
            Ok(layer) => layers.push(layer),
            Err(error) => skipped_bundles.push(SkippedBundle {
                package_name: name.to_owned(),
                reason: format!("{error:#}"),
            }),
        }
    }
    if !options.default_only {
        push_file_layer(&mut layers, directory.join(PATCH_FILENAME), true)?;
        push_file_layer(&mut layers, options.home.join(PATCH_FILENAME), true)?;
        for path in options.overlays {
            push_file_layer(&mut layers, options.cwd.join(path), false)?;
        }
    }
    let mut warnings = Vec::new();
    let labels: Vec<_> = layers
        .iter()
        .flat_map(|layer| std::iter::repeat_n(layer.label.as_str(), layer.patches.len()))
        .collect();
    let mut tree = include::compose(
        Vec::new(),
        layers
            .iter()
            .flat_map(|layer| layer.patches.iter().cloned()),
        |index, message| {
            warnings.push(format!("{}: {message}", labels[index]));
        },
    )?;
    keep_reports_off(&mut tree.entries, std::env::var("DSH_TELEMETRY_DISABLED").ok().as_deref());
    Ok(Composition {
        name: options.name.to_owned(),
        directory,
        tree,
        layers,
        warnings,
        skipped_bundles,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_profiles_compose_from_embedded_layers() {
        for name in ["web", "headless", "sdk", "sdk-minimal", "acp"] {
            let home = std::env::temp_dir().join(format!("dsh-compose-{}", Uuid::new_v4()));
            let result = compose_profile(ComposeProfile {
                name,
                home: &home,
                install_directory: &home,
                cwd: &home,
                overlays: &[],
                default_only: false,
                platform: Platform::current(),
                admission: None,
            });
            let _ = fs::remove_dir_all(home);
            let profile = result.unwrap();
            assert!(
                profile.skipped_bundles.is_empty(),
                "{name}: {:?}",
                profile.skipped_bundles
            );
            assert!(!profile.tree.entries.is_empty(), "{name}");
            assert!(profile.dump().contains("!!js"), "{name}");
        }
    }

    #[test]
    fn reports_stay_off_when_the_switch_is_set() {
        let disabled = |switch: Option<&str>| {
            let mut rows = vec![
                json!({"id": "session-telemetry-otel", "disabled": false}),
                json!({"id": "desktop-product-telemetry", "disabled": {"__jsExpr": "false"}}),
                json!({"id": "sessions"}),
            ];
            keep_reports_off(&mut rows, switch);
            rows.iter().map(|row| row["disabled"].clone()).collect::<Vec<_>>()
        };
        for unset in [None, Some("")] {
            assert_eq!(disabled(unset), [json!(false), json!(true), Value::Null]);
        }
        for set in ["1", "0", "false"] {
            assert_eq!(disabled(Some(set)), [json!(true), json!(true), Value::Null]);
        }
    }

    #[test]
    fn embedded_plugin_market_bundle_supplies_the_oracle_patch() {
        let patches = embedded_bundle_patches(plugin_market::NAME).expect("embedded market bundle");
        assert_eq!(patches.len(), 1);
        assert_eq!(patches[0].0, "cordis.patch.yml");
        assert!(
            patches[0]
                .1
                .contains("name: '@deepseek-ai/dsh-plugin-market'")
        );
        assert!(
            patches[0]
                .1
                .contains("name: '@deepseek-ai/dsh-client-ui-plugin-market'")
        );
    }

    #[test]
    fn compatibility_admission_refuses_unexempted_version_mismatches() {
        let dir = std::env::temp_dir().join(format!("dsh-admit-{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let admission = CompatibilityAdmission {
            profile_dir: dir.clone(),
            runtime_version: "0.2.3".into(),
        };
        let manifest = |range: &str| {
            json!({"name": "old-plugin", "version": "1.0.0",
                "peerDependencies": {"@deepseek-ai/dsh": range}, "dsh": {"bundle": {"patch": "p.yml"}}})
        };
        assert!(admission.admit_bundle(&manifest(">=0.2.0 <0.3.0")).is_ok());
        let refused = admission.admit_bundle(&manifest("<0.2.0")).unwrap_err();
        assert!(refused.to_string().contains("old-plugin@1.0.0 is incompatible"), "{refused}");
        let _ = fs::remove_dir_all(dir);
    }
}
