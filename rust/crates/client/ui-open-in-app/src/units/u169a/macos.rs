//! macOS native catalog, icon extraction, and launch behavior for workspace directories.
//!
//! This is the native desktop counterpart of the oracle's Host open-in-app
//! catalog. Commands are argv arrays (never shell strings), application rows
//! retain the oracle catalog order, Terminal uses its fixed
//! `open -a Terminal <path>` launcher, Finder's directory row uses the shell
//! open verb, and file reveal uses `open -R <path>`.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    process::Stdio,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use dsh_prelude::{serde_json, tokio};
use dsh_ui_prelude::Locale;

use super::{
    applications::app_label_key,
    locales::message,
    outcome::{OpenInAppOutcome, OpenInAppPathFailure},
    view::{OpenTargetApplication, OpenTargetOperation},
};

/// Early-failure watch window used by the shipped Host configuration.
pub const LAUNCH_WATCH: Duration = Duration::from_millis(1000);
/// Per-command deadline for icon extraction (`plutil` and `sips`).
pub const ICON_TIMEOUT: Duration = Duration::from_secs(5);
/// A 128px PNG icon is small; refusing larger output keeps every published row bounded.
pub const MAX_ICON_BYTES: usize = 512 * 1024;

/// One argv invocation. The program and every argument stay separate all the
/// way into `Command`, so spaces in application or workspace names need no quoting.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CommandSpec {
    pub program: String,
    pub args: Vec<String>,
}

impl CommandSpec {
    fn with_path(program: &str, args: &[String], path: &str) -> Self {
        let mut args = args.to_vec();
        args.push(path.into());
        Self {
            program: program.into(),
            args,
        }
    }
}

/// How one resolved macOS catalog row launches a workspace directory.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MacOpenLaunch {
    /// The operating-system open verb (`open <path>`), used by Finder.
    ShellOpen,
    /// `open -a <application> <path>`; the application spelling is exactly the
    /// resolved bundle path except Terminal's oracle-fixed `Terminal` name.
    OpenApplication(String),
    /// Xcode primarily uses `xed <path>` and falls back to opening the bundle.
    Xcode { bundle: PathBuf },
}

/// One installed application in oracle catalog order.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MacResolvedApplication {
    pub id: String,
    pub launch: MacOpenLaunch,
    /// Bundle whose `.icns` artwork the picker row uses.
    pub icon_bundle: Option<PathBuf>,
}

impl MacResolvedApplication {
    /// Primary command plus the oracle fallback chain. Fallbacks are tried only
    /// when the primary launcher did not launch.
    pub fn commands_for_path(&self, path: &str) -> Vec<CommandSpec> {
        match &self.launch {
            MacOpenLaunch::ShellOpen => vec![CommandSpec::with_path("open", &[], path)],
            MacOpenLaunch::OpenApplication(application) => vec![CommandSpec::with_path(
                "open",
                &["-a".into(), application.clone()],
                path,
            )],
            MacOpenLaunch::Xcode { bundle } => vec![
                CommandSpec::with_path("xed", &[], path),
                CommandSpec::with_path(
                    "open",
                    &["-a".into(), bundle.to_string_lossy().into_owned()],
                    path,
                ),
            ],
        }
    }
}

/// `open -a Terminal <path>`: Terminal is a fixed OS entry in the oracle catalog.
pub fn terminal_command(path: &str) -> CommandSpec {
    CommandSpec::with_path("open", &["-a".into(), "Terminal".into()], path)
}

/// `open -R <path>`: select the file or directory in Finder.
pub fn reveal_in_finder_command(path: &str) -> CommandSpec {
    CommandSpec::with_path("open", &["-R".into()], path)
}

/// `open <path>`: open a workspace directory through the operating system's open verb.
pub fn finder_open_command(path: &str) -> CommandSpec {
    CommandSpec::with_path("open", &[], path)
}

/// `open -a <resolved Visual Studio Code bundle> <path>`.
pub fn vscode_command(bundle: &Path, path: &str) -> CommandSpec {
    CommandSpec::with_path(
        "open",
        &["-a".into(), bundle.to_string_lossy().into_owned()],
        path,
    )
}

/// Environment scrub shared by launches and extraction helpers: credential-shaped
/// names and harness-private `DSH_*` names never leak implicitly. GUI adapters also
/// strip `ELECTRON_RUN_AS_NODE`, whose inherited Node mode breaks Electron CLIs.
fn scrub_environment(
    entries: impl IntoIterator<Item = (String, String)>,
    remove_electron_node: bool,
) -> HashMap<String, String> {
    entries
        .into_iter()
        .filter(|(name, _)| {
            let upper = name.to_ascii_uppercase();
            !upper.contains("KEY")
                && !upper.contains("PASSWORD")
                && !upper.contains("SECRET")
                && !upper.contains("TOKEN")
                && !upper.starts_with("DSH_")
                && !(remove_electron_node && upper == "ELECTRON_RUN_AS_NODE")
        })
        .collect()
}

/// Build the current process's scrubbed child environment.
pub fn scrubbed_child_env(remove_electron_node: bool) -> HashMap<String, String> {
    scrub_environment(std::env::vars(), remove_electron_node)
}

fn command(spec: &CommandSpec) -> tokio::process::Command {
    let mut command = tokio::process::Command::new(&spec.program);
    command
        .args(&spec.args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .env_clear()
        .envs(scrubbed_child_env(true));
    command
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum LaunchOutcome {
    Launched,
    Missing,
    Failed,
}

/// Run one GUI launcher and classify only its early settlement. A process still
/// running when the watch window closes is a successful handoff and is left running.
async fn run_launcher(spec: &CommandSpec, watch: Duration) -> LaunchOutcome {
    let mut child = match command(spec).spawn() {
        Ok(child) => child,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return LaunchOutcome::Missing;
        }
        Err(_) => return LaunchOutcome::Failed,
    };
    match tokio::time::timeout(watch, child.wait()).await {
        Err(_) => LaunchOutcome::Launched,
        Ok(Ok(status)) if status.success() => LaunchOutcome::Launched,
        Ok(Ok(_)) | Ok(Err(_)) => LaunchOutcome::Failed,
    }
}

/// Launch one exact command chain, trying a fallback only after a primary failure.
pub async fn launch_commands(commands: &[CommandSpec]) -> bool {
    for spec in commands {
        if run_launcher(spec, LAUNCH_WATCH).await == LaunchOutcome::Launched {
            return true;
        }
    }
    false
}

/// Really open the workspace in macOS Terminal through the oracle's fixed launcher.
pub async fn open_terminal_at(path: &str) -> OpenInAppOutcome {
    if run_launcher(&terminal_command(path), LAUNCH_WATCH).await == LaunchOutcome::Launched {
        OpenInAppOutcome::Opened
    } else {
        OpenInAppOutcome::Failed(OpenInAppPathFailure::OpenError)
    }
}

/// Really reveal the file or directory in Finder.
pub async fn reveal_in_finder(path: &str) -> OpenInAppOutcome {
    if run_launcher(&reveal_in_finder_command(path), LAUNCH_WATCH).await == LaunchOutcome::Launched
    {
        OpenInAppOutcome::Revealed
    } else {
        OpenInAppOutcome::Failed(OpenInAppPathFailure::RevealError)
    }
}

/// Really open the workspace in the first resolved VS Code bundle.
pub async fn open_vscode_at(path: &str) -> OpenInAppOutcome {
    let Some(bundle) = resolve_bundle(&default_application_roots(), &["Visual Studio Code.app"])
    else {
        return OpenInAppOutcome::Failed(OpenInAppPathFailure::OpenError);
    };
    if run_launcher(&vscode_command(&bundle, path), LAUNCH_WATCH).await == LaunchOutcome::Launched {
        OpenInAppOutcome::Opened
    } else {
        OpenInAppOutcome::Failed(OpenInAppPathFailure::OpenError)
    }
}

fn resolve_bundle(roots: &[PathBuf], names: &[&str]) -> Option<PathBuf> {
    roots.iter().find_map(|root| {
        names
            .iter()
            .map(|name| root.join(name))
            .find(|candidate| candidate.is_dir())
    })
}

/// The oracle's macOS application-directory roots, in resolution order.
pub fn default_application_roots() -> Vec<PathBuf> {
    let mut roots = vec![PathBuf::from("/Applications")];
    if let Some(home) = std::env::var_os("HOME") {
        roots.push(PathBuf::from(home).join("Applications"));
    }
    roots
}

fn bundle_rule(id: &str, names: &[&str]) -> (String, Vec<String>) {
    (id.into(), names.iter().map(|name| (*name).into()).collect())
}

/// macOS rows from the oracle catalog, before availability filtering.
/// Platform-specific Windows/Linux rows are absent by construction.
fn macos_bundle_rules() -> Vec<(String, Vec<String>)> {
    [
        ("cursor", &["Cursor.app"][..]),
        ("vscode", &["Visual Studio Code.app"][..]),
        ("vscodeinsiders", &["Visual Studio Code - Insiders.app"][..]),
        ("windsurf", &["Windsurf.app"][..]),
        ("zed", &["Zed.app", "Zed Preview.app"][..]),
        ("sublimetext", &["Sublime Text.app"][..]),
        ("androidstudio", &["Android Studio.app"][..]),
        (
            "intellij",
            &[
                "IntelliJ IDEA.app",
                "IntelliJ IDEA Ultimate.app",
                "IntelliJ IDEA CE.app",
            ][..],
        ),
        (
            "pycharm",
            &[
                "PyCharm.app",
                "PyCharm Professional.app",
                "PyCharm CE.app",
                "PyCharm Community.app",
            ][..],
        ),
        ("webstorm", &["WebStorm.app"][..]),
        ("phpstorm", &["PhpStorm.app"][..]),
        ("goland", &["GoLand.app"][..]),
        ("rider", &["Rider.app", "JetBrains Rider.app"][..]),
        ("rustrover", &["RustRover.app"][..]),
        ("fork", &["Fork.app"][..]),
        ("sourcetree", &["Sourcetree.app"][..]),
        ("github", &["GitHub Desktop.app"][..]),
        ("tower", &["Tower.app"][..]),
        ("gitkraken", &["GitKraken.app"][..]),
        ("smartgit", &["SmartGit.app"][..]),
        ("sublimemerge", &["Sublime Merge.app"][..]),
        ("ghostty", &["Ghostty.app"][..]),
        ("warp", &["Warp.app"][..]),
        ("iterm", &["iTerm.app"][..]),
        ("kitty", &["kitty.app"][..]),
    ]
    .into_iter()
    .map(|(id, names)| bundle_rule(id, names))
    .collect()
}

async fn command_output(program: &str, args: &[&str], timeout: Duration) -> Option<Vec<u8>> {
    let mut command = tokio::process::Command::new(program);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .env_clear()
        .envs(scrubbed_child_env(false));
    let output = match tokio::time::timeout(timeout, command.output()).await {
        Ok(Ok(output)) => output,
        Ok(Err(_)) | Err(_) => return None,
    };
    output.status.success().then_some(output.stdout)
}

/// Resolve the oracle Xcode entry through `xcode-select -p`; renamed and Beta
/// bundles are accepted when the selected developer directory lives inside one.
pub async fn resolve_xcode() -> Option<PathBuf> {
    let output = command_output("xcode-select", &["-p"], Duration::from_millis(1000)).await?;
    let developer = String::from_utf8(output).ok()?;
    let developer = developer.trim();
    if developer.is_empty() {
        return None;
    }
    let bundle = Path::new(developer).parent()?.parent()?;
    (bundle
        .extension()
        .is_some_and(|extension| extension == "app")
        && bundle.is_dir())
    .then(|| bundle.to_path_buf())
}

/// Resolve installed macOS applications in exact oracle catalog order. Fixed
/// Finder and Terminal entries are always present on macOS; optional bundles
/// appear only after their `.app` directory is verified.
pub async fn resolve_macos_catalog_with_roots(
    application_roots: &[PathBuf],
) -> Vec<MacResolvedApplication> {
    let mut rows = vec![MacResolvedApplication {
        id: "finder".into(),
        launch: MacOpenLaunch::ShellOpen,
        icon_bundle: Some(PathBuf::from("/System/Library/CoreServices/Finder.app")),
    }];
    for (id, names) in macos_bundle_rules() {
        // Xcode sits after Sublime Text in the oracle catalog even though it is
        // not a bundle-name locator. Keep that ordering while resolving it below.
        if id == "androidstudio" {
            if let Some(bundle) = resolve_xcode().await {
                rows.push(MacResolvedApplication {
                    id: "xcode".into(),
                    launch: MacOpenLaunch::Xcode {
                        bundle: bundle.clone(),
                    },
                    icon_bundle: Some(bundle),
                });
            }
        }
        let name_refs: Vec<&str> = names.iter().map(String::as_str).collect();
        if let Some(bundle) = resolve_bundle(application_roots, &name_refs) {
            rows.push(MacResolvedApplication {
                id: id.clone(),
                launch: MacOpenLaunch::OpenApplication(bundle.to_string_lossy().into_owned()),
                icon_bundle: Some(bundle),
            });
        }
    }
    rows.push(MacResolvedApplication {
        id: "terminal".into(),
        launch: MacOpenLaunch::OpenApplication("Terminal".into()),
        icon_bundle: Some(PathBuf::from("/System/Applications/Utilities/Terminal.app")),
    });
    rows
}

/// Resolve the macOS catalog with the oracle's default `/Applications` then
/// `~/Applications` search order.
pub async fn resolve_macos_catalog() -> Vec<MacResolvedApplication> {
    resolve_macos_catalog_with_roots(&default_application_roots()).await
}

/// Locate the icon file declared by a bundle plist JSON document, or the first
/// `.icns` in `Contents/Resources` when the declaration is absent or malformed.
pub fn declared_icon_file(plist_json: Option<&[u8]>, resources: &Path) -> Option<PathBuf> {
    let mut declared = plist_json.and_then(|json| {
        let value = serde_json::from_slice::<serde_json::Value>(json).ok()?;
        value
            .get("CFBundleIconFile")
            .and_then(serde_json::Value::as_str)
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
    });
    if let Some(name) = declared.as_mut() {
        if !name.ends_with(".icns") {
            name.push_str(".icns");
        }
    }
    let icon = declared.or_else(|| {
        fs::read_dir(resources).ok()?.find_map(|entry| {
            let entry = entry.ok()?;
            entry
                .file_name()
                .to_str()
                .filter(|name| name.ends_with(".icns"))
                .map(str::to_owned)
        })
    })?;
    let path = resources.join(icon);
    path.is_file().then_some(path)
}

fn temp_work_dir() -> Option<PathBuf> {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_nanos();
    let path = std::env::temp_dir().join(format!("dsh-open-in-app-{}-{stamp}", std::process::id()));
    fs::create_dir(&path).ok()?;
    Some(path)
}

/// Extract one bundle icon as a bounded 128px PNG using the oracle's exact
/// `plutil` declaration lookup, Resources fallback, and `sips` conversion.
pub async fn extract_bundle_icon_png(bundle: &Path) -> Option<Vec<u8>> {
    let resources = bundle.join("Contents").join("Resources");
    let plist = bundle.join("Contents").join("Info.plist");
    let plist_text = command_output(
        "plutil",
        &["-convert", "json", "-o", "-", &plist.to_string_lossy()],
        ICON_TIMEOUT,
    )
    .await;
    let icns = declared_icon_file(plist_text.as_deref(), &resources)?;
    let work = temp_work_dir()?;
    let out = work.join("icon.png");
    let result = async {
        command_output(
            "sips",
            &[
                "-s",
                "format",
                "png",
                "-Z",
                "128",
                &icns.to_string_lossy(),
                "--out",
                &out.to_string_lossy(),
            ],
            ICON_TIMEOUT,
        )
        .await?;
        let bytes = fs::read(&out).ok()?;
        (bytes.len() <= MAX_ICON_BYTES).then_some(bytes)
    }
    .await;
    let _cleanup_error = fs::remove_dir_all(&work);
    result
}

/// Canonical padded base64, sufficient for the PNG data URL carried by picker rows.
pub fn encode_base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut encoded = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let first = u32::from(chunk[0]) << 16;
        let second = u32::from(*chunk.get(1).unwrap_or(&0)) << 8;
        let third = u32::from(*chunk.get(2).unwrap_or(&0));
        let value = first | second | third;
        encoded.push(ALPHABET[((value >> 18) & 63) as usize] as char);
        encoded.push(ALPHABET[((value >> 12) & 63) as usize] as char);
        encoded.push(if chunk.len() > 1 {
            ALPHABET[((value >> 6) & 63) as usize] as char
        } else {
            '='
        });
        encoded.push(if chunk.len() > 2 {
            ALPHABET[(value & 63) as usize] as char
        } else {
            '='
        });
    }
    encoded
}

/// Extract the row icon and encode it for `OpenTargetApplication.icon`.
pub async fn bundle_icon_data_url(bundle: &Path) -> Option<String> {
    let bytes = extract_bundle_icon_png(bundle).await?;
    Some(format!("data:image/png;base64,{}", encode_base64(&bytes)))
}

/// Native workspace catalog plus launch operations shaped for the shared picker.
pub struct MacOpenInApp {
    applications: Vec<MacResolvedApplication>,
}

impl MacOpenInApp {
    /// Resolve the running Mac's catalog. The fixed catalog itself bounds memory:
    /// rows and cached row metadata cannot grow with workspace or session count.
    pub async fn detect() -> Self {
        Self::detect_in(&default_application_roots()).await
    }

    /// Resolution seam for tests and sandboxed hosts.
    pub async fn detect_in(application_roots: &[PathBuf]) -> Self {
        Self {
            applications: resolve_macos_catalog_with_roots(application_roots).await,
        }
    }

    /// Resolved catalog rows in oracle order.
    pub fn resolved_applications(&self) -> &[MacResolvedApplication] {
        &self.applications
    }

    /// Build picker application metadata with localized oracle names and native
    /// bundle artwork. An extraction failure leaves the shared control's generic
    /// fallback glyph, exactly like the oracle's 404 icon response.
    pub async fn picker_applications(&self, locale: Locale) -> Vec<OpenTargetApplication> {
        let mut rows = Vec::with_capacity(self.applications.len());
        for application in &self.applications {
            let Some(key) = app_label_key(&application.id) else {
                continue;
            };
            let icon = match &application.icon_bundle {
                Some(bundle) => bundle_icon_data_url(bundle).await,
                None => None,
            };
            rows.push(OpenTargetApplication {
                id: application.id.clone(),
                name: message(locale, key),
                icon,
            });
        }
        rows
    }

    /// Execute a picker operation natively. `Default` uses the macOS shell open
    /// verb; an explicit application uses its verified oracle launcher chain;
    /// `Reveal` always selects the target in Finder.
    pub async fn open(&self, path: &str, operation: OpenTargetOperation) -> OpenInAppOutcome {
        match operation {
            OpenTargetOperation::Reveal => reveal_in_finder(path).await,
            OpenTargetOperation::Default => {
                if run_launcher(&finder_open_command(path), LAUNCH_WATCH).await
                    == LaunchOutcome::Launched
                {
                    OpenInAppOutcome::Opened
                } else {
                    OpenInAppOutcome::Failed(OpenInAppPathFailure::OpenError)
                }
            }
            OpenTargetOperation::Application(id) => {
                let Some(application) = self
                    .applications
                    .iter()
                    .find(|application| application.id == id)
                else {
                    return OpenInAppOutcome::Failed(OpenInAppPathFailure::OpenError);
                };
                let commands = application.commands_for_path(path);
                if launch_commands(&commands).await {
                    OpenInAppOutcome::Opened
                } else {
                    OpenInAppOutcome::Failed(OpenInAppPathFailure::OpenError)
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_terminal_finder_and_vscode_commands() {
        assert_eq!(
            terminal_command("/tmp/a workspace"),
            CommandSpec {
                program: "open".into(),
                args: vec!["-a".into(), "Terminal".into(), "/tmp/a workspace".into()],
            }
        );
        assert_eq!(
            reveal_in_finder_command("/tmp/a workspace/file.rs"),
            CommandSpec {
                program: "open".into(),
                args: vec!["-R".into(), "/tmp/a workspace/file.rs".into()],
            }
        );
        assert_eq!(
            finder_open_command("/tmp/a workspace"),
            CommandSpec {
                program: "open".into(),
                args: vec!["/tmp/a workspace".into()],
            }
        );
        assert_eq!(
            vscode_command(
                Path::new("/Applications/Visual Studio Code.app"),
                "/tmp/a workspace"
            ),
            CommandSpec {
                program: "open".into(),
                args: vec![
                    "-a".into(),
                    "/Applications/Visual Studio Code.app".into(),
                    "/tmp/a workspace".into()
                ],
            }
        );
    }

    #[test]
    fn scrub_drops_credentials_dsh_and_electron_node_only() {
        let env = scrub_environment(
            [
                ("DSH_OPEN_IN_APP_SCRUB".into(), "hidden".into()),
                ("OPEN_IN_APP_TEST_TOKEN".into(), "hidden".into()),
                ("OPEN_IN_APP_TEST_PASSWORD".into(), "hidden".into()),
                ("ELECTRON_RUN_AS_NODE".into(), "1".into()),
                ("OPEN_IN_APP_TEST_PLAIN".into(), "visible".into()),
                ("PATH".into(), "/usr/bin".into()),
            ],
            true,
        );
        assert!(!env.contains_key("DSH_OPEN_IN_APP_SCRUB"));
        assert!(!env.contains_key("OPEN_IN_APP_TEST_TOKEN"));
        assert!(!env.contains_key("OPEN_IN_APP_TEST_PASSWORD"));
        assert!(!env.contains_key("ELECTRON_RUN_AS_NODE"));
        assert_eq!(env.get("OPEN_IN_APP_TEST_PLAIN"), Some(&"visible".into()));
        assert_eq!(env.get("PATH"), Some(&"/usr/bin".into()));
    }

    #[test]
    fn base64_is_canonical_padded_encoding() {
        assert_eq!(encode_base64(b""), "");
        assert_eq!(encode_base64(b"f"), "Zg==");
        assert_eq!(encode_base64(b"fo"), "Zm8=");
        assert_eq!(encode_base64(b"foo"), "Zm9v");
    }

    #[test]
    fn icon_declaration_accepts_extensionless_names() {
        let root =
            std::env::temp_dir().join(format!("dsh-open-in-app-icon-test-{}", std::process::id()));
        let resources = root.join("Contents").join("Resources");
        fs::create_dir_all(&resources).unwrap();
        fs::write(resources.join("AppIcon.icns"), b"icns").unwrap();
        let plist = br#"{"CFBundleIconFile":"AppIcon"}"#;
        assert_eq!(
            declared_icon_file(Some(plist), &resources),
            Some(resources.join("AppIcon.icns"))
        );
        let _cleanup_error = fs::remove_dir_all(&root);
    }

    #[cfg(target_os = "macos")]
    #[dsh_prelude::tokio::test]
    async fn extracts_real_finder_icon_as_bounded_png() {
        let bytes = extract_bundle_icon_png(Path::new("/System/Library/CoreServices/Finder.app"))
            .await
            .expect("Finder ships an extractable icon");
        assert!(bytes.len() <= MAX_ICON_BYTES);
        assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
    }

    #[cfg(target_os = "macos")]
    #[ignore = "opens visible Terminal and Finder windows"]
    #[dsh_prelude::tokio::test]
    async fn really_opens_terminal_and_reveals_finder() {
        let root = std::env::temp_dir().join(format!(
            "dsh-open-in-app-real-launch-{}",
            std::process::id()
        ));
        fs::create_dir_all(&root).unwrap();
        let path = root.to_string_lossy().into_owned();
        assert_eq!(open_terminal_at(&path).await, OpenInAppOutcome::Opened);
        assert_eq!(reveal_in_finder(&path).await, OpenInAppOutcome::Revealed);
        // `open` returns once LaunchServices accepts the handoff; give the GUI
        // applications a moment to consume the directory before removing it.
        tokio::time::sleep(Duration::from_secs(2)).await;
        let _cleanup_error = fs::remove_dir_all(&root);
    }

    #[dsh_prelude::tokio::test]
    async fn catalog_order_is_finder_editors_terminals_after_filtering() {
        let root = std::env::temp_dir().join(format!(
            "dsh-open-in-app-catalog-test-{}",
            std::process::id()
        ));
        fs::create_dir_all(root.join("Visual Studio Code.app")).unwrap();
        fs::create_dir_all(root.join("Cursor.app")).unwrap();
        let rows = resolve_macos_catalog_with_roots(&[root.clone()]).await;
        let ids: Vec<&str> = rows.iter().map(|row| row.id.as_str()).collect();
        let finder = ids.iter().position(|id| *id == "finder").unwrap();
        let cursor = ids.iter().position(|id| *id == "cursor").unwrap();
        let vscode = ids.iter().position(|id| *id == "vscode").unwrap();
        let terminal = ids.iter().position(|id| *id == "terminal").unwrap();
        assert!(finder < cursor);
        assert!(cursor < vscode);
        assert!(vscode < terminal);
        assert_eq!(ids.last(), Some(&"terminal"));
        let _cleanup_error = fs::remove_dir_all(&root);
    }
}
