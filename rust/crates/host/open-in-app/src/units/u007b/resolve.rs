//! One resolution pass over the catalog, plus the host-command and executable
//! hooks it runs on.
//!
//! `resolveOpenInAppApps` resolves every catalog entry once per plugin life so
//! a click, menu open, or page reload never re-runs detection; the returned map
//! is the mutable authority the routes serve. SSH launches resolve nothing.
//! The Windows registry is read at most once per pass.

use std::collections::HashMap;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use dsh_prelude::serde_json::Value;

#[cfg(windows)]
#[path = "../../../../../../computer-use/src/windows/icons.rs"]
mod icons;

use super::{
    OpenInAppApp, OpenInAppIconSource, OpenInAppInternals, OpenInAppLocator, OpenInAppPlatform,
    OpenInAppPlatformSpec, OpenInAppResolvedLaunch, expand_candidate, is_dir, open_in_app_catalog,
    parse_registry_dump, resolve_locator_with_hooks,
};

/// A boxed future with an owned result, as the hooks are object-safe.
pub type BoxedReady<T> = Pin<Box<dyn std::future::Future<Output = T> + Send + 'static>>;

/// Runs one bounded host command (`xcode-select`, `reg.exe`, `plutil`, `sips`).
///
/// Windows GUI children run hidden; a command that fails, exits nonzero, or
/// exceeds its deadline answers `None`, which has exactly one meaning here:
/// the fact it would prove is unavailable.
pub trait OpenInAppRunner: Send + Sync {
    /// Stdout of one command on exit 0, or `None` on any failure.
    fn output<'a>(
        &'a self,
        command: &'a str,
        args: &'a [String],
        timeout_ms: u64,
        windows_hide: bool,
    ) -> BoxedReady<Option<String>>;
}

/// Resolves a PATH name in the execution world shared with the mounted
/// subprocess provider. `None` means the name is not on PATH.
pub type ExecutableResolver =
    Arc<dyn Fn(String) -> BoxedReady<Option<String>> + Send + Sync>;

/// Host-command hooks and deadlines of one plugin activation.
#[derive(Clone)]
pub struct OpenInAppHooks {
    pub run: Arc<dyn OpenInAppRunner>,
    pub resolve_executable: ExecutableResolver,
}

impl OpenInAppHooks {
    /// The process runner with in-process PATH resolution, for compositions
    /// that mount no subprocess service.
    pub fn process(internals: OpenInAppInternals) -> Self {
        let fallback = internals.clone();
        Self {
            run: Arc::new(ProcessRunner),
            resolve_executable: Arc::new(move |name: String| {
                let internals = fallback.clone();
                Box::pin(async move { super::resolve_executable(&name, &internals).await })
                    as std::pin::Pin<Box<dyn std::future::Future<Output = Option<String>> + Send>>
            }),
        }
    }
}

/// The process runner: `tokio::process` with no shell, scrubbed stdio, and a
/// deadline per command.
pub struct ProcessRunner;

impl OpenInAppRunner for ProcessRunner {
    fn output<'a>(
        &'a self,
        command: &'a str,
        args: &'a [String],
        timeout_ms: u64,
        windows_hide: bool,
    ) -> BoxedReady<Option<String>> {
        let command = command.to_owned();
        let args = args.to_vec();
        Box::pin(async move {
            let mut process = tokio::process::Command::new(&command);
            process
                .args(&args)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::null());
            #[cfg(target_os = "windows")]
            if windows_hide {
                process.creation_flags(0x08000000);
            }
            let _ = windows_hide;
            let child = process.output();
            match tokio::time::timeout(std::time::Duration::from_millis(timeout_ms), child).await {
                Ok(Ok(output)) if output.status.success() => {
                    Some(String::from_utf8_lossy(&output.stdout).into_owned())
                }
                Ok(_) | Err(_) => None,
            }
        })
    }
}

/// Registry facts one pass reads: the `App Paths` table and the Uninstall
/// records, both keyed by their parsed fields.
#[derive(Clone, Debug, Default)]
pub struct RegistryView {
    /// Lower-cased registered executable name to its `App Paths` default value.
    pub app_paths: HashMap<String, String>,
    /// `(DisplayName, InstallLocation, DisplayIcon)` per Uninstall record.
    pub install_records: Vec<(String, Option<String>, Option<String>)>,
}

const APP_PATHS_ROOTS: [&str; 2] = [
    "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\App Paths",
    "HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\App Paths",
];
const UNINSTALL_ROOTS: [&str; 3] = [
    "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
    "HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
    "HKLM\\SOFTWARE\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
];

/// Read the pass's registry facts with one `reg.exe query /s` per root. A root
/// that fails contributes nothing; the first `App Paths` entry of a name wins.
pub async fn read_registry_view(
    hooks: &OpenInAppHooks,
    internals: &OpenInAppInternals,
    timeout_ms: u64,
) -> RegistryView {
    let mut view = RegistryView::default();
    for root in APP_PATHS_ROOTS {
        let args = ["query".to_owned(), root.to_owned(), "/s".to_owned()];
        let Some(dump) = hooks.run.output("reg.exe", &args, timeout_ms, true).await else {
            continue;
        };
        for (key, values) in parse_registry_dump(&dump) {
            let exe = key.rsplit('\\').next().unwrap_or_default().to_ascii_lowercase();
            let Some(target) = values.get("(Default)") else {
                continue;
            };
            if !exe.ends_with(".exe") || view.app_paths.contains_key(&exe) {
                continue;
            }
            let unquoted = target.trim_matches('"');
            if let Some(expanded) = super::expand_registry_value(unquoted, internals) {
                view.app_paths.insert(exe, expanded);
            }
        }
    }
    for root in UNINSTALL_ROOTS {
        let args = ["query".to_owned(), root.to_owned(), "/s".to_owned()];
        let Some(dump) = hooks.run.output("reg.exe", &args, timeout_ms, true).await else {
            continue;
        };
        for values in parse_registry_dump(&dump).into_values() {
            let Some(display_name) = values.get("DisplayName") else {
                continue;
            };
            view.install_records.push((
                display_name.clone(),
                values.get("InstallLocation").cloned(),
                values.get("DisplayIcon").cloned(),
            ));
        }
    }
    view
}

/// The catalog entry's spec for one platform.
pub fn spec_for(app: &OpenInAppApp, platform: OpenInAppPlatform) -> Option<&OpenInAppPlatformSpec> {
    app.platforms.get(&platform)
}

fn executable_icon(path: &str, internals: &OpenInAppInternals) -> Option<OpenInAppIconSource> {
    (internals.platform == OpenInAppPlatform::Win32)
        .then(|| OpenInAppIconSource::Executable { path: path.into() })
}

/// Resolve one locator, including the icon source its verified launcher owns.
async fn locate(
    locator: &OpenInAppLocator,
    hooks: &OpenInAppHooks,
    internals: &OpenInAppInternals,
    registry: &RegistryView,
    probe_timeout_ms: u64,
) -> Option<OpenInAppResolvedLaunch> {
    match locator {
        OpenInAppLocator::Fixed { icon_path, .. } => {
            let launch = resolve_locator_with_hooks(locator, internals, hooks, registry, probe_timeout_ms).await?;
            // A fixed entry ships with its OS, so the icon path is trusted
            // rather than probed; only an unset variable drops the claim.
            let icon = expand_candidate(icon_path, internals).map(|path| {
                if internals.platform == OpenInAppPlatform::Win32 {
                    OpenInAppIconSource::Executable { path }
                } else {
                    OpenInAppIconSource::AppBundle { path }
                }
            });
            Some(OpenInAppResolvedLaunch {
                launch,
                fallback_launch: None,
                icon,
            })
        }
        OpenInAppLocator::App { fs_names } => {
            for root in &internals.application_roots {
                for name in fs_names {
                    let bundle = root.join(name);
                    if is_dir(&bundle) {
                        return Some(OpenInAppResolvedLaunch {
                            launch: super::OpenInAppLaunch::Argv {
                                command: "open".into(),
                                args: vec![
                                    "-a".into(),
                                    bundle.to_string_lossy().into_owned(),
                                    super::PATH_TOKEN.into(),
                                ],
                                env: None,
                                windows_hide: None,
                            },
                            fallback_launch: None,
                            icon: Some(OpenInAppIconSource::AppBundle {
                                path: bundle.to_string_lossy().into_owned(),
                            }),
                        });
                    }
                }
            }
            None
        }
        OpenInAppLocator::Xcode => {
            let developer = hooks
                .run
                .output("xcode-select", &["-p".to_owned()], probe_timeout_ms, true)
                .await?;
            let developer = std::path::Path::new(developer.trim()).to_path_buf();
            let bundle = developer.parent()?.parent()?.to_path_buf();
            if !bundle.extension().is_some_and(|extension| extension == "app") || !is_dir(&bundle) {
                return None;
            }
            let bundle = bundle.to_string_lossy().into_owned();
            let path_arg = vec![super::PATH_TOKEN.to_owned()];
            Some(OpenInAppResolvedLaunch {
                launch: super::OpenInAppLaunch::Argv {
                    command: "xed".into(),
                    args: path_arg.clone(),
                    env: None,
                    windows_hide: None,
                },
                fallback_launch: Some(super::OpenInAppLaunch::Argv {
                    command: "open".into(),
                    args: vec!["-a".to_owned(), bundle.clone(), super::PATH_TOKEN.to_owned()],
                    env: None,
                    windows_hide: None,
                }),
                icon: Some(OpenInAppIconSource::AppBundle { path: bundle }),
            })
        }
        OpenInAppLocator::Cli { .. } | OpenInAppLocator::File { .. } => {
            let launch =
                resolve_locator_with_hooks(locator, internals, hooks, registry, probe_timeout_ms).await?;
            let icon = launch_command(&launch).and_then(|path| executable_icon(&path, internals));
            Some(OpenInAppResolvedLaunch {
                launch,
                fallback_launch: None,
                icon,
            })
        }
        OpenInAppLocator::Scan { .. }
        | OpenInAppLocator::GithubDesktop { .. }
        | OpenInAppLocator::AppPaths { .. }
        | OpenInAppLocator::InstallRecord { .. } => {
            let launch =
                resolve_locator_with_hooks(locator, internals, hooks, registry, probe_timeout_ms).await?;
            let icon = launch_command(&launch).and_then(|path| executable_icon(&path, internals));
            Some(OpenInAppResolvedLaunch {
                launch,
                fallback_launch: None,
                icon,
            })
        }
        OpenInAppLocator::Desktop { .. } => {
            let launch =
                resolve_locator_with_hooks(locator, internals, hooks, registry, probe_timeout_ms).await?;
            Some(OpenInAppResolvedLaunch {
                launch,
                fallback_launch: None,
                icon: None,
            })
        }
    }
}

fn launch_command(launch: &super::OpenInAppLaunch) -> Option<String> {
    match launch {
        super::OpenInAppLaunch::Argv { command, .. } => Some(command.clone()),
        super::OpenInAppLaunch::ShellOpen => None,
    }
}

/// Resolve one entry against a pass-shared registry view.
pub async fn resolve_with_view(
    app: &OpenInAppApp,
    hooks: &OpenInAppHooks,
    internals: &OpenInAppInternals,
    registry: &RegistryView,
    probe_timeout_ms: u64,
) -> Option<OpenInAppResolvedLaunch> {
    let spec = spec_for(app, internals.platform)?;
    for locator in &spec.locators {
        if let Some(found) = locate(locator, hooks, internals, registry, probe_timeout_ms).await {
            return Some(found);
        }
    }
    None
}

/// Resolve one catalog entry on this host: this platform's locators are tried
/// in order and the first verified launcher wins.
pub async fn resolve_launch(
    app: &OpenInAppApp,
    hooks: &OpenInAppHooks,
    internals: &OpenInAppInternals,
    probe_timeout_ms: u64,
) -> Option<OpenInAppResolvedLaunch> {
    if internals.ssh {
        return None;
    }
    let registry = read_registry_view(hooks, internals, probe_timeout_ms).await;
    resolve_with_view(app, hooks, internals, &registry, probe_timeout_ms).await
}

/// Resolve the whole catalog once, in menu order. An SSH launch resolves an
/// empty list without probing.
pub async fn resolve_open_in_app_apps(
    hooks: &OpenInAppHooks,
    internals: &OpenInAppInternals,
    probe_timeout_ms: u64,
) -> Vec<(String, OpenInAppResolvedLaunch)> {
    if internals.ssh {
        return Vec::new();
    }
    let registry = read_registry_view(hooks, internals, probe_timeout_ms).await;
    let mut resolved = Vec::new();
    for app in open_in_app_catalog() {
        if let Some(launch) =
            resolve_with_view(&app, hooks, internals, &registry, probe_timeout_ms).await
        {
            resolved.push((app.id, launch));
        }
    }
    resolved
}

/// Parse one `plutil -convert json` dump for `CFBundleIconFile`.
pub fn bundle_icon_file(plist_json: &str) -> Option<String> {
    let value: Value = serde_json::from_str(plist_json).ok()?;
    let declared = value.get("CFBundleIconFile")?.as_str()?;
    if declared.is_empty() {
        return None;
    }
    Some(if declared.ends_with(".icns") {
        declared.to_owned()
    } else {
        format!("{declared}.icns")
    })
}

/// Icon extraction shared by both icon routes and their tests.
pub struct IconExtractor {
    hooks: OpenInAppHooks,
    icon_timeout_ms: u64,
    counter: Mutex<u64>,
}

/// One extracted icon: its bytes and the media type the icon route serves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtractedIcon {
    pub bytes: Vec<u8>,
    pub content_type: &'static str,
}

impl IconExtractor {
    pub fn new(hooks: OpenInAppHooks, icon_timeout_ms: u64) -> Self {
        Self {
            hooks,
            icon_timeout_ms,
            counter: Mutex::new(0),
        }
    }

    fn work_directory(&self) -> std::path::PathBuf {
        let mut counter = self.counter.lock().expect("icon work counter poisoned");
        *counter += 1;
        std::env::temp_dir().join(format!(
            "dsh-open-in-app-{}-{}",
            std::process::id(),
            *counter
        ))
    }

    /// Convert one bundle's `.icns` to a 128px PNG.
    async fn bundle_icon(&self, bundle: &str) -> Option<Vec<u8>> {
        let resources = std::path::Path::new(bundle).join("Contents").join("Resources");
        let plist = std::path::Path::new(bundle)
            .join("Contents")
            .join("Info.plist")
            .to_string_lossy()
            .into_owned();
        let args = vec![
            "-convert".to_owned(),
            "json".to_owned(),
            "-o".to_owned(),
            "-".to_owned(),
            plist,
        ];
        let declared = self
            .hooks
            .run
            .output("plutil", &args, self.icon_timeout_ms, true)
            .await
            .as_deref()
            .and_then(bundle_icon_file);
        let icon_file = match declared {
            Some(declared) => declared,
            None => {
                let mut entries = tokio::fs::read_dir(&resources).await.ok()?;
                let mut found = None;
                while let Ok(Some(entry)) = entries.next_entry().await {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    if name.ends_with(".icns") {
                        found = Some(name);
                        break;
                    }
                }
                found?
            }
        };
        let icns = resources.join(&icon_file);
        if !tokio::fs::metadata(&icns).await.is_ok_and(|metadata| metadata.is_file()) {
            return None;
        }
        let work = self.work_directory();
        tokio::fs::create_dir_all(&work).await.ok()?;
        let output = work.join("icon.png");
        let args = vec![
            "-s".to_owned(),
            "format".to_owned(),
            "png".to_owned(),
            "-Z".to_owned(),
            "128".to_owned(),
            icns.to_string_lossy().into_owned(),
            "--out".to_owned(),
            output.to_string_lossy().into_owned(),
        ];
        let produced = self
            .hooks
            .run
            .output("sips", &args, self.icon_timeout_ms, true)
            .await;
        let bytes = match produced {
            Some(_) => tokio::fs::read(&output).await.ok(),
            None => None,
        };
        let _ = tokio::fs::remove_dir_all(&work).await;
        bytes
    }

    /// Extract the icon of one resolved application, or `None` when this host
    /// serves none: every extraction failure answers 404 at the route. Linux
    /// follows the desktop entry's `Icon=` key, which no catalog entry on this
    /// host resolves through, so it answers `None`.
    pub async fn extract(
        &self,
        _app: &OpenInAppApp,
        resolved: &OpenInAppResolvedLaunch,
    ) -> Option<ExtractedIcon> {
        let icon = resolved.icon.as_ref()?;
        let bytes = match icon {
            OpenInAppIconSource::AppBundle { path } => self.bundle_icon(path).await?,
            #[cfg(windows)]
            OpenInAppIconSource::Executable { path } => {
                let path = path.clone();
                let task = tokio::task::spawn_blocking(move || icons::executable_png(&path));
                tokio::time::timeout(std::time::Duration::from_millis(self.icon_timeout_ms), task)
                    .await.ok()?.ok()??
            }
            #[cfg(not(windows))]
            OpenInAppIconSource::Executable { .. } => return None,
        };
        Some(ExtractedIcon {
            bytes,
            content_type: "image/png",
        })
    }
}
