//! Migration unit `u007b` for `packages/host/open-in-app`.
//!
//! Implements the compile-time application catalog, verified platform locator
//! resolution, Windows registry parsing/scanning, launch-argument substitution,
//! detached launch outcome semantics, and icon-source derivation.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use dsh_prelude::serde::{Deserialize, Serialize};

pub const PATH_TOKEN: &str = "{path}";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OpenInAppPlatform {
    Darwin,
    Win32,
    Linux,
}
impl OpenInAppPlatform {
    pub fn current() -> Self {
        #[cfg(target_os = "macos")]
        return Self::Darwin;
        #[cfg(target_os = "windows")]
        return Self::Win32;
        #[cfg(all(unix, not(target_os = "macos")))]
        return Self::Linux;
        #[allow(unreachable_code)]
        Self::Linux
    }
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "darwin" => Some(Self::Darwin),
            "win32" | "windows" => Some(Self::Win32),
            "linux" => Some(Self::Linux),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum OpenInAppLaunch {
    Argv {
        command: String,
        args: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        env: Option<HashMap<String, String>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        windows_hide: Option<bool>,
    },
    ShellOpen,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenInAppLocator {
    Fixed {
        launch: OpenInAppLaunch,
        icon_path: String,
    },
    App {
        fs_names: Vec<String>,
    },
    Xcode,
    Cli {
        name: String,
        args: Vec<String>,
        requires_desktop: bool,
    },
    File {
        candidates: Vec<String>,
        args: Vec<String>,
    },
    Scan {
        root: String,
        name_prefix: String,
        relative_launcher: String,
        args: Vec<String>,
    },
    AppPaths {
        exe: String,
        args: Vec<String>,
    },
    InstallRecord {
        display_name_prefix: String,
        relative_launcher: Option<String>,
        args: Vec<String>,
    },
    GithubDesktop {
        root: String,
    },
    Desktop {
        desktop_id: String,
        args: Vec<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenInAppPlatformSpec {
    pub locators: Vec<OpenInAppLocator>,
    pub desktop_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenInAppApp {
    pub id: String,
    pub platforms: HashMap<OpenInAppPlatform, OpenInAppPlatformSpec>,
}

fn argv(command: impl Into<String>, args: &[&str]) -> OpenInAppLaunch {
    OpenInAppLaunch::Argv {
        command: command.into(),
        args: strings(args),
        env: None,
        windows_hide: None,
    }
}

fn strings(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).into()).collect()
}

fn cli(name: &str, args: &[&str]) -> OpenInAppLocator {
    OpenInAppLocator::Cli {
        name: name.into(),
        args: strings(args),
        requires_desktop: false,
    }
}

fn desktop_cli(name: &str, args: &[&str]) -> OpenInAppLocator {
    OpenInAppLocator::Cli {
        name: name.into(),
        args: strings(args),
        requires_desktop: true,
    }
}

fn file(candidates: &[&str], args: &[&str]) -> OpenInAppLocator {
    OpenInAppLocator::File {
        candidates: strings(candidates),
        args: strings(args),
    }
}

fn app_paths(exe: &str, args: &[&str]) -> OpenInAppLocator {
    OpenInAppLocator::AppPaths {
        exe: exe.into(),
        args: strings(args),
    }
}

fn spec(locators: Vec<OpenInAppLocator>) -> OpenInAppPlatformSpec {
    OpenInAppPlatformSpec {
        locators,
        desktop_id: None,
    }
}

fn desktop_spec(desktop_id: &str, locators: Vec<OpenInAppLocator>) -> OpenInAppPlatformSpec {
    OpenInAppPlatformSpec {
        locators,
        desktop_id: Some(desktop_id.into()),
    }
}

fn app(id: &str, entries: &[(OpenInAppPlatform, OpenInAppPlatformSpec)]) -> OpenInAppApp {
    OpenInAppApp {
        id: id.into(),
        platforms: entries.iter().cloned().collect(),
    }
}

fn scan(root: &str, prefix: &str, launcher: &str, args: &[&str]) -> OpenInAppLocator {
    OpenInAppLocator::Scan {
        root: root.into(),
        name_prefix: prefix.into(),
        relative_launcher: launcher.into(),
        args: strings(args),
    }
}

fn install_record(prefix: &str, launcher: Option<&str>, args: &[&str]) -> OpenInAppLocator {
    OpenInAppLocator::InstallRecord {
        display_name_prefix: prefix.into(),
        relative_launcher: launcher.map(str::to_string),
        args: strings(args),
    }
}

/// Compile-time catalog transcribed from the TypeScript oracle. Resolution is
/// data-driven; platforms not represented in an entry resolve as absent rather
/// than falling back to another platform's launcher.
pub fn open_in_app_catalog() -> Vec<OpenInAppApp> {
    vec![
        app(
            "finder",
            &[(
                OpenInAppPlatform::Darwin,
                spec(vec![OpenInAppLocator::Fixed {
                    launch: OpenInAppLaunch::ShellOpen,
                    icon_path: "/System/Library/CoreServices/Finder.app".into(),
                }]),
            )],
        ),
        app(
            "explorer",
            &[(
                OpenInAppPlatform::Win32,
                spec(vec![OpenInAppLocator::Fixed {
                    launch: OpenInAppLaunch::ShellOpen,
                    icon_path: "${SystemRoot}/explorer.exe".into(),
                }]),
            )],
        ),
        app(
            "filemanager",
            &[(
                OpenInAppPlatform::Linux,
                spec(vec![desktop_cli("xdg-open", &[])]),
            )],
        ),
        app(
            "cursor",
            &[
                (
                    OpenInAppPlatform::Darwin,
                    spec(vec![OpenInAppLocator::App {
                        fs_names: strings(&["Cursor.app"]),
                    }]),
                ),
                (
                    OpenInAppPlatform::Win32,
                    spec(vec![
                        app_paths("Cursor.exe", &[]),
                        install_record("Cursor", None, &[]),
                        file(&["${LOCALAPPDATA}/Programs/cursor/Cursor.exe"], &[]),
                    ]),
                ),
                (OpenInAppPlatform::Linux, spec(vec![cli("cursor", &[])])),
            ],
        ),
        app(
            "vscode",
            &[
                (
                    OpenInAppPlatform::Darwin,
                    spec(vec![OpenInAppLocator::App {
                        fs_names: strings(&["Visual Studio Code.app"]),
                    }]),
                ),
                (
                    OpenInAppPlatform::Win32,
                    spec(vec![
                        app_paths("Code.exe", &[]),
                        install_record("Microsoft Visual Studio Code", Some("Code.exe"), &[]),
                        file(
                            &[
                                "${LOCALAPPDATA}/Programs/Microsoft VS Code/Code.exe",
                                "${ProgramFiles}/Microsoft VS Code/Code.exe",
                            ],
                            &[],
                        ),
                    ]),
                ),
                (
                    OpenInAppPlatform::Linux,
                    desktop_spec("code", vec![cli("code", &[])]),
                ),
            ],
        ),
        app(
            "vscodeinsiders",
            &[
                (
                    OpenInAppPlatform::Darwin,
                    spec(vec![OpenInAppLocator::App {
                        fs_names: strings(&["Visual Studio Code - Insiders.app"]),
                    }]),
                ),
                (
                    OpenInAppPlatform::Win32,
                    spec(vec![
                        app_paths("Code - Insiders.exe", &[]),
                        install_record(
                            "Microsoft Visual Studio Code Insiders",
                            Some("Code - Insiders.exe"),
                            &[],
                        ),
                        file(
                            &[
                                "${LOCALAPPDATA}/Programs/Microsoft VS Code Insiders/Code - Insiders.exe",
                            ],
                            &[],
                        ),
                    ]),
                ),
                (
                    OpenInAppPlatform::Linux,
                    desktop_spec("code-insiders", vec![cli("code-insiders", &[])]),
                ),
            ],
        ),
        app(
            "windsurf",
            &[
                (
                    OpenInAppPlatform::Darwin,
                    spec(vec![OpenInAppLocator::App {
                        fs_names: strings(&["Windsurf.app"]),
                    }]),
                ),
                (
                    OpenInAppPlatform::Win32,
                    spec(vec![
                        app_paths("Windsurf.exe", &[]),
                        install_record("Windsurf", None, &[]),
                        file(&["${LOCALAPPDATA}/Programs/Windsurf/Windsurf.exe"], &[]),
                    ]),
                ),
                (OpenInAppPlatform::Linux, spec(vec![cli("windsurf", &[])])),
            ],
        ),
        app(
            "zed",
            &[
                (
                    OpenInAppPlatform::Darwin,
                    spec(vec![OpenInAppLocator::App {
                        fs_names: strings(&["Zed.app", "Zed Preview.app"]),
                    }]),
                ),
                (
                    OpenInAppPlatform::Linux,
                    desktop_spec(
                        "dev.zed.Zed",
                        vec![
                            cli("zed", &[]),
                            OpenInAppLocator::Desktop {
                                desktop_id: "dev.zed.Zed".into(),
                                args: strings(&[]),
                            },
                        ],
                    ),
                ),
            ],
        ),
        app(
            "sublimetext",
            &[
                (
                    OpenInAppPlatform::Darwin,
                    spec(vec![OpenInAppLocator::App {
                        fs_names: strings(&["Sublime Text.app"]),
                    }]),
                ),
                (
                    OpenInAppPlatform::Win32,
                    spec(vec![
                        app_paths("sublime_text.exe", &[]),
                        install_record("Sublime Text", None, &[]),
                        file(&["${ProgramFiles}/Sublime Text/sublime_text.exe"], &[]),
                    ]),
                ),
                (
                    OpenInAppPlatform::Linux,
                    desktop_spec("sublime_text", vec![cli("subl", &[])]),
                ),
            ],
        ),
        app(
            "xcode",
            &[(
                OpenInAppPlatform::Darwin,
                spec(vec![OpenInAppLocator::Xcode]),
            )],
        ),
        app(
            "androidstudio",
            &[
                (
                    OpenInAppPlatform::Darwin,
                    spec(vec![OpenInAppLocator::App {
                        fs_names: strings(&["Android Studio.app"]),
                    }]),
                ),
                (
                    OpenInAppPlatform::Win32,
                    spec(vec![
                        install_record("Android Studio", Some("bin/studio64.exe"), &[]),
                        file(
                            &["${ProgramFiles}/Android/Android Studio/bin/studio64.exe"],
                            &[],
                        ),
                    ]),
                ),
                (
                    OpenInAppPlatform::Linux,
                    spec(vec![
                        cli("studio", &[]),
                        file(
                            &[
                                "~/.local/share/JetBrains/Toolbox/scripts/studio",
                                "/opt/android-studio/bin/studio.sh",
                            ],
                            &[],
                        ),
                    ]),
                ),
            ],
        ),
        app(
            "intellij",
            &[
                (
                    OpenInAppPlatform::Darwin,
                    spec(vec![OpenInAppLocator::App {
                        fs_names: strings(&[
                            "IntelliJ IDEA.app",
                            "IntelliJ IDEA Ultimate.app",
                            "IntelliJ IDEA CE.app",
                        ]),
                    }]),
                ),
                (
                    OpenInAppPlatform::Win32,
                    spec(vec![
                        scan(
                            "${ProgramFiles}/JetBrains",
                            "IntelliJ IDEA",
                            "bin/idea64.exe",
                            &[],
                        ),
                        install_record("IntelliJ IDEA", Some("bin/idea64.exe"), &[]),
                    ]),
                ),
                (
                    OpenInAppPlatform::Linux,
                    spec(vec![
                        cli("idea", &[]),
                        file(&["~/.local/share/JetBrains/Toolbox/scripts/idea"], &[]),
                    ]),
                ),
            ],
        ),
        app(
            "pycharm",
            &[
                (
                    OpenInAppPlatform::Darwin,
                    spec(vec![OpenInAppLocator::App {
                        fs_names: strings(&[
                            "PyCharm.app",
                            "PyCharm Professional.app",
                            "PyCharm CE.app",
                            "PyCharm Community.app",
                        ]),
                    }]),
                ),
                (
                    OpenInAppPlatform::Win32,
                    spec(vec![
                        scan(
                            "${ProgramFiles}/JetBrains",
                            "PyCharm",
                            "bin/pycharm64.exe",
                            &[],
                        ),
                        install_record("PyCharm", Some("bin/pycharm64.exe"), &[]),
                    ]),
                ),
                (
                    OpenInAppPlatform::Linux,
                    spec(vec![
                        cli("pycharm", &[]),
                        file(&["~/.local/share/JetBrains/Toolbox/scripts/pycharm"], &[]),
                    ]),
                ),
            ],
        ),
        app(
            "webstorm",
            &[
                (
                    OpenInAppPlatform::Darwin,
                    spec(vec![OpenInAppLocator::App {
                        fs_names: strings(&["WebStorm.app"]),
                    }]),
                ),
                (
                    OpenInAppPlatform::Win32,
                    spec(vec![
                        scan(
                            "${ProgramFiles}/JetBrains",
                            "WebStorm",
                            "bin/webstorm64.exe",
                            &[],
                        ),
                        install_record("WebStorm", Some("bin/webstorm64.exe"), &[]),
                    ]),
                ),
                (
                    OpenInAppPlatform::Linux,
                    spec(vec![
                        cli("webstorm", &[]),
                        file(&["~/.local/share/JetBrains/Toolbox/scripts/webstorm"], &[]),
                    ]),
                ),
            ],
        ),
        app(
            "phpstorm",
            &[
                (
                    OpenInAppPlatform::Darwin,
                    spec(vec![OpenInAppLocator::App {
                        fs_names: strings(&["PhpStorm.app"]),
                    }]),
                ),
                (
                    OpenInAppPlatform::Win32,
                    spec(vec![
                        scan(
                            "${ProgramFiles}/JetBrains",
                            "PhpStorm",
                            "bin/phpstorm64.exe",
                            &[],
                        ),
                        install_record("PhpStorm", Some("bin/phpstorm64.exe"), &[]),
                    ]),
                ),
                (
                    OpenInAppPlatform::Linux,
                    spec(vec![
                        cli("phpstorm", &[]),
                        file(&["~/.local/share/JetBrains/Toolbox/scripts/phpstorm"], &[]),
                    ]),
                ),
            ],
        ),
        app(
            "goland",
            &[
                (
                    OpenInAppPlatform::Darwin,
                    spec(vec![OpenInAppLocator::App {
                        fs_names: strings(&["GoLand.app"]),
                    }]),
                ),
                (
                    OpenInAppPlatform::Win32,
                    spec(vec![
                        scan(
                            "${ProgramFiles}/JetBrains",
                            "GoLand",
                            "bin/goland64.exe",
                            &[],
                        ),
                        install_record("GoLand", Some("bin/goland64.exe"), &[]),
                    ]),
                ),
                (
                    OpenInAppPlatform::Linux,
                    spec(vec![
                        cli("goland", &[]),
                        file(&["~/.local/share/JetBrains/Toolbox/scripts/goland"], &[]),
                    ]),
                ),
            ],
        ),
        app(
            "rider",
            &[
                (
                    OpenInAppPlatform::Darwin,
                    spec(vec![OpenInAppLocator::App {
                        fs_names: strings(&["Rider.app", "JetBrains Rider.app"]),
                    }]),
                ),
                (
                    OpenInAppPlatform::Win32,
                    spec(vec![
                        scan("${ProgramFiles}/JetBrains", "Rider", "bin/rider64.exe", &[]),
                        install_record("Rider", Some("bin/rider64.exe"), &[]),
                    ]),
                ),
                (
                    OpenInAppPlatform::Linux,
                    spec(vec![
                        cli("rider", &[]),
                        file(&["~/.local/share/JetBrains/Toolbox/scripts/rider"], &[]),
                    ]),
                ),
            ],
        ),
        app(
            "rustrover",
            &[
                (
                    OpenInAppPlatform::Darwin,
                    spec(vec![OpenInAppLocator::App {
                        fs_names: strings(&["RustRover.app"]),
                    }]),
                ),
                (
                    OpenInAppPlatform::Win32,
                    spec(vec![
                        scan(
                            "${ProgramFiles}/JetBrains",
                            "RustRover",
                            "bin/rustrover64.exe",
                            &[],
                        ),
                        install_record("RustRover", Some("bin/rustrover64.exe"), &[]),
                    ]),
                ),
                (
                    OpenInAppPlatform::Linux,
                    spec(vec![
                        cli("rustrover", &[]),
                        file(&["~/.local/share/JetBrains/Toolbox/scripts/rustrover"], &[]),
                    ]),
                ),
            ],
        ),
        app(
            "fork",
            &[
                (
                    OpenInAppPlatform::Darwin,
                    spec(vec![OpenInAppLocator::App {
                        fs_names: strings(&["Fork.app"]),
                    }]),
                ),
                (
                    OpenInAppPlatform::Win32,
                    spec(vec![
                        install_record("Fork", None, &[]),
                        file(&["${LOCALAPPDATA}/Fork/Fork.exe"], &[]),
                    ]),
                ),
            ],
        ),
        app(
            "sourcetree",
            &[(
                OpenInAppPlatform::Darwin,
                spec(vec![OpenInAppLocator::App {
                    fs_names: strings(&["Sourcetree.app"]),
                }]),
            )],
        ),
        app(
            "github",
            &[
                (
                    OpenInAppPlatform::Darwin,
                    spec(vec![OpenInAppLocator::App {
                        fs_names: strings(&["GitHub Desktop.app"]),
                    }]),
                ),
                (
                    OpenInAppPlatform::Win32,
                    spec(vec![OpenInAppLocator::GithubDesktop {
                        root: "${LOCALAPPDATA}/GitHubDesktop".into(),
                    }]),
                ),
            ],
        ),
        app(
            "tower",
            &[(
                OpenInAppPlatform::Darwin,
                spec(vec![OpenInAppLocator::App {
                    fs_names: strings(&["Tower.app"]),
                }]),
            )],
        ),
        app(
            "gitkraken",
            &[(
                OpenInAppPlatform::Darwin,
                spec(vec![OpenInAppLocator::App {
                    fs_names: strings(&["GitKraken.app"]),
                }]),
            )],
        ),
        app(
            "smartgit",
            &[(
                OpenInAppPlatform::Darwin,
                spec(vec![OpenInAppLocator::App {
                    fs_names: strings(&["SmartGit.app"]),
                }]),
            )],
        ),
        app(
            "sublimemerge",
            &[
                (
                    OpenInAppPlatform::Darwin,
                    spec(vec![OpenInAppLocator::App {
                        fs_names: strings(&["Sublime Merge.app"]),
                    }]),
                ),
                (
                    OpenInAppPlatform::Win32,
                    spec(vec![
                        app_paths("sublime_merge.exe", &[]),
                        install_record("Sublime Merge", None, &[]),
                        file(&["${ProgramFiles}/Sublime Merge/sublime_merge.exe"], &[]),
                    ]),
                ),
                (
                    OpenInAppPlatform::Linux,
                    desktop_spec("sublime_merge", vec![cli("smerge", &[])]),
                ),
            ],
        ),
        app(
            "ghostty",
            &[
                (
                    OpenInAppPlatform::Darwin,
                    spec(vec![OpenInAppLocator::App {
                        fs_names: strings(&["Ghostty.app"]),
                    }]),
                ),
                (
                    OpenInAppPlatform::Linux,
                    desktop_spec(
                        "com.mitchellh.ghostty",
                        vec![
                            cli("ghostty", &["--working-directory={path}"]),
                            OpenInAppLocator::Desktop {
                                desktop_id: "com.mitchellh.ghostty".into(),
                                args: strings(&["--working-directory={path}"]),
                            },
                        ],
                    ),
                ),
            ],
        ),
        app(
            "warp",
            &[(
                OpenInAppPlatform::Darwin,
                spec(vec![OpenInAppLocator::App {
                    fs_names: strings(&["Warp.app"]),
                }]),
            )],
        ),
        app(
            "iterm",
            &[(
                OpenInAppPlatform::Darwin,
                spec(vec![OpenInAppLocator::App {
                    fs_names: strings(&["iTerm.app"]),
                }]),
            )],
        ),
        app(
            "kitty",
            &[
                (
                    OpenInAppPlatform::Darwin,
                    spec(vec![OpenInAppLocator::App {
                        fs_names: strings(&["kitty.app"]),
                    }]),
                ),
                (
                    OpenInAppPlatform::Linux,
                    desktop_spec(
                        "kitty",
                        vec![
                            cli("kitty", &["--directory"]),
                            OpenInAppLocator::Desktop {
                                desktop_id: "kitty".into(),
                                args: strings(&["--directory"]),
                            },
                        ],
                    ),
                ),
            ],
        ),
        app(
            "terminal",
            &[(
                OpenInAppPlatform::Darwin,
                spec(vec![OpenInAppLocator::Fixed {
                    launch: argv("open", &["-a", "Terminal"]),
                    icon_path: "/System/Applications/Utilities/Terminal.app".into(),
                }]),
            )],
        ),
        app(
            "windowsterminal",
            &[(OpenInAppPlatform::Win32, spec(vec![cli("wt", &["-d"])]))],
        ),
        app(
            "gitbash",
            &[(
                OpenInAppPlatform::Win32,
                spec(vec![
                    install_record("Git version", Some("git-bash.exe"), &["--cd={path}"]),
                    file(&["${ProgramFiles}/Git/git-bash.exe"], &["--cd={path}"]),
                ]),
            )],
        ),
        app(
            "gnometerminal",
            &[(
                OpenInAppPlatform::Linux,
                desktop_spec(
                    "org.gnome.Terminal",
                    vec![
                        cli("gnome-terminal", &["--working-directory={path}"]),
                        OpenInAppLocator::Desktop {
                            desktop_id: "org.gnome.Terminal".into(),
                            args: strings(&["--working-directory={path}"]),
                        },
                    ],
                ),
            )],
        ),
        app(
            "konsole",
            &[(
                OpenInAppPlatform::Linux,
                desktop_spec(
                    "org.kde.konsole",
                    vec![
                        cli("konsole", &["--workdir"]),
                        OpenInAppLocator::Desktop {
                            desktop_id: "org.kde.konsole".into(),
                            args: strings(&["--workdir"]),
                        },
                    ],
                ),
            )],
        ),
    ]
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenInAppIconSource {
    AppBundle { path: String },
    Executable { path: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenInAppResolvedLaunch {
    pub launch: OpenInAppLaunch,
    pub fallback_launch: Option<OpenInAppLaunch>,
    pub icon: Option<OpenInAppIconSource>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OpenInAppInternals {
    pub platform: OpenInAppPlatform,
    pub ssh: bool,
    pub application_roots: Vec<PathBuf>,
    pub env: HashMap<String, String>,
    pub home: PathBuf,
}

impl Default for OpenInAppInternals {
    fn default() -> Self {
        let env: HashMap<String, String> = std::env::vars().collect();
        let home = env
            .get("HOME")
            .or_else(|| env.get("USERPROFILE"))
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/"));
        Self {
            platform: OpenInAppPlatform::current(),
            ssh: env.contains_key("SSH_CONNECTION") || env.contains_key("SSH_CLIENT"),
            application_roots: vec![PathBuf::from("/Applications"), home.join("Applications")],
            env,
            home,
        }
    }
}

/// Windows registry facts consumed by `App Paths` and install-record locators.
pub type WindowsRegistryView = (
    HashMap<String, String>,
    Vec<(String, Option<String>, Option<String>)>,
);

const APP_PATHS_ROOTS: &[&str] = &[
    "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\App Paths",
    "HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\App Paths",
];
const UNINSTALL_ROOTS: &[&str] = &[
    "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
    "HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
    "HKLM\\SOFTWARE\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
];

/// Read one resolution pass's Windows registry view through bounded `reg.exe
/// query /s` commands. Absent or failing roots contribute no facts.
pub async fn read_windows_registry_view(internals: &OpenInAppInternals) -> WindowsRegistryView {
    let mut app_paths = HashMap::new();
    let mut install_records = Vec::new();
    if internals.platform != OpenInAppPlatform::Win32 {
        return (app_paths, install_records);
    }
    for root in APP_PATHS_ROOTS {
        let Some(dump) = command_stdout("reg.exe", &["query", root, "/s"]).await else {
            continue;
        };
        for (key, values) in parse_registry_dump(&dump) {
            let exe = key
                .rsplit('\\')
                .next()
                .unwrap_or_default()
                .to_ascii_lowercase();
            let Some(target) = values.get("(Default)") else {
                continue;
            };
            if !exe.ends_with(".exe") || app_paths.contains_key(&exe) {
                continue;
            }
            if let Some(expanded) = expand_registry_value(target.trim_matches('"'), internals) {
                app_paths.insert(exe, expanded);
            }
        }
    }
    for root in UNINSTALL_ROOTS {
        let Some(dump) = command_stdout("reg.exe", &["query", root, "/s"]).await else {
            continue;
        };
        for values in parse_registry_dump(&dump).values() {
            let Some(display) = values.get("DisplayName") else {
                continue;
            };
            install_records.push((
                display.clone(),
                values.get("InstallLocation").cloned(),
                values.get("DisplayIcon").cloned(),
            ));
        }
    }
    (app_paths, install_records)
}

/// Expand `${VAR}` references and leading `~/`; one unset variable invalidates
/// the whole candidate rather than leaving template text in a launch path.
pub fn expand_candidate(template: &str, internals: &OpenInAppInternals) -> Option<String> {
    let mut out = String::new();
    let mut rest = template;
    while let Some(start) = rest.find("${") {
        out.push_str(&rest[..start]);
        let tail = &rest[start + 2..];
        let end = tail.find('}')?;
        let name = &tail[..end];
        out.push_str(internals.env.get(name)?);
        rest = &tail[end + 1..];
    }
    out.push_str(rest);
    if let Some(stripped) = out.strip_prefix("~/") {
        Some(internals.home.join(stripped).to_string_lossy().into_owned())
    } else {
        Some(out)
    }
}

/// Expand `%VAR%` references in Windows registry values.
pub fn expand_registry_value(value: &str, internals: &OpenInAppInternals) -> Option<String> {
    let mut out = String::new();
    let mut rest = value;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let tail = &rest[start + 1..];
        let end = tail.find('%')?;
        let name = &tail[..end];
        out.push_str(internals.env.get(name)?);
        rest = &tail[end + 1..];
    }
    out.push_str(rest);
    Some(out)
}

/// Parse `reg.exe query <root> /s` into key -> value-name -> data. The localized
/// default value is canonicalized by its parenthesized spelling to `(Default)`.
pub fn parse_registry_dump(dump: &str) -> HashMap<String, HashMap<String, String>> {
    let mut keys = HashMap::new();
    let mut current: Option<String> = None;
    for line in dump.lines() {
        if line.starts_with("HK") {
            let key = line.trim().to_string();
            keys.insert(key.clone(), HashMap::new());
            current = Some(key);
            continue;
        }
        let Some(key) = current.as_ref() else {
            continue;
        };
        let trimmed = line.trim();
        let Some(pos) = trimmed
            .find("REG_SZ")
            .or_else(|| trimmed.find("REG_EXPAND_SZ"))
        else {
            continue;
        };
        let name = trimmed[..pos].trim();
        let data = trimmed[pos..]
            .split_once(char::is_whitespace)
            .map(|(_, data)| data.trim())
            .unwrap_or("");
        let canonical = if name.starts_with('(') && name.ends_with(')') {
            "(Default)"
        } else {
            name
        };
        keys.get_mut(key)
            .expect("current key exists")
            .insert(canonical.into(), data.into());
    }
    keys
}

fn is_file(path: impl AsRef<Path>) -> bool {
    path.as_ref().is_file()
}
fn is_dir(path: impl AsRef<Path>) -> bool {
    path.as_ref().is_dir()
}

/// Version-aware lexical ordering key used by scan locators. Numeric runs
/// compare numerically, so `2.10` is newer than `2.9`.
pub fn version_sort_key(name: &str) -> Vec<(u8, u64, String)> {
    let mut key = Vec::new();
    let mut digits = String::new();
    let mut text = String::new();
    let flush_text = |text: &mut String, key: &mut Vec<(u8, u64, String)>| {
        if !text.is_empty() {
            key.push((1, 0, std::mem::take(text)));
        }
    };
    for c in name.chars() {
        if c.is_ascii_digit() {
            flush_text(&mut text, &mut key);
            digits.push(c);
        } else {
            if !digits.is_empty() {
                key.push((0, digits.parse().unwrap_or(0), std::mem::take(&mut digits)));
            }
            text.push(c);
        }
    }
    if !digits.is_empty() {
        key.push((0, digits.parse().unwrap_or(0), digits));
    }
    flush_text(&mut text, &mut key);
    key
}

/// Find the newest versioned child under root matching `name_prefix`.
pub async fn scan_versioned_launcher(
    root: &str,
    prefix: &str,
    relative_launcher: &str,
    internals: &OpenInAppInternals,
) -> Option<PathBuf> {
    let root = expand_candidate(root, internals)?;
    let mut entries = Vec::new();
    let mut read = tokio::fs::read_dir(root).await.ok()?;
    while let Ok(Some(entry)) = read.next_entry().await {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with(prefix) && entry.file_type().await.is_ok_and(|kind| kind.is_dir()) {
            entries.push((name, entry.path()));
        }
    }
    entries.sort_by_key(|(name, _)| version_sort_key(name));
    for (_, path) in entries.into_iter().rev() {
        let launcher = path.join(relative_launcher);
        if is_file(&launcher) {
            return Some(launcher);
        }
    }
    None
}

fn argv_with_path(command: String, template_args: &[String], path: &str) -> OpenInAppLaunch {
    let mut args: Vec<String> = template_args
        .iter()
        .map(|arg| arg.replace(PATH_TOKEN, path))
        .collect();
    if !template_args.iter().any(|arg| arg.contains(PATH_TOKEN)) {
        args.push(path.into());
    }
    OpenInAppLaunch::Argv {
        command,
        args,
        env: None,
        windows_hide: None,
    }
}

/// Resolve PATH names in-process using PATH/PATHEXT stat probes; no shell or `which`.
pub async fn resolve_executable(name: &str, internals: &OpenInAppInternals) -> Option<String> {
    if name.contains('/') || name.contains('\\') {
        return is_file(name).then(|| name.into());
    }
    let path_var = internals.env.get("PATH")?;
    let extensions: Vec<String> = if internals.platform == OpenInAppPlatform::Win32 {
        internals
            .env
            .get("PATHEXT")
            .map(|v| v.split(';').map(str::to_string).collect())
            .unwrap_or_else(|| vec![".exe".into(), ".cmd".into(), ".bat".into()])
    } else {
        vec![String::new()]
    };
    for directory in path_var.split(if internals.platform == OpenInAppPlatform::Win32 {
        ';'
    } else {
        ':'
    }) {
        for extension in &extensions {
            let candidate = Path::new(directory).join(format!("{name}{extension}"));
            if is_file(&candidate) {
                return Some(candidate.to_string_lossy().into_owned());
            }
        }
    }
    None
}

/// Fields of one parsed XDG desktop entry used by locator resolution.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DesktopEntry {
    pub exec: Option<String>,
    pub try_exec: Option<String>,
    pub icon: Option<String>,
}

/// Parse the `[Desktop Entry]` section's literal fields; action sections and
/// comments are ignored exactly as in the TypeScript oracle.
pub fn desktop_entry_fields(text: &str) -> HashMap<String, String> {
    let mut main = false;
    let mut fields = HashMap::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            main = trimmed == "[Desktop Entry]";
            continue;
        }
        if !main || trimmed.starts_with('#') {
            continue;
        }
        if let Some((name, value)) = trimmed.split_once('=') {
            if !name.trim().is_empty() {
                fields.insert(name.trim().into(), value.trim().into());
            }
        }
    }
    fields
}

pub fn parse_desktop_entry(text: &str) -> DesktopEntry {
    let fields = desktop_entry_fields(text);
    DesktopEntry {
        exec: fields.get("Exec").cloned(),
        try_exec: fields.get("TryExec").cloned(),
        icon: fields.get("Icon").cloned(),
    }
}

/// XDG data directories in precedence order, with freedesktop defaults.
pub fn xdg_data_directories(internals: &OpenInAppInternals) -> Vec<PathBuf> {
    let mut out = vec![
        internals
            .env
            .get("XDG_DATA_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| internals.home.join(".local/share")),
    ];
    out.extend(
        internals
            .env
            .get("XDG_DATA_DIRS")
            .map(String::as_str)
            .unwrap_or("/usr/local/share:/usr/share")
            .split(':')
            .filter(|part| !part.is_empty())
            .map(PathBuf::from),
    );
    out
}

pub async fn find_desktop_entry(
    desktop_id: &str,
    internals: &OpenInAppInternals,
) -> Option<DesktopEntry> {
    for directory in xdg_data_directories(internals) {
        let path = directory
            .join("applications")
            .join(format!("{desktop_id}.desktop"));
        if let Ok(text) = tokio::fs::read_to_string(path).await {
            return Some(parse_desktop_entry(&text));
        }
    }
    None
}

/// First token of an `Exec=` value: quoted path or the run up to whitespace.
pub fn exec_command(exec: Option<&str>) -> Option<String> {
    let exec = exec?;
    if let Some(rest) = exec.strip_prefix('"') {
        if let Some(end) = rest.find('"') {
            return Some(rest[..end].into());
        }
    }
    exec.split_whitespace().next().map(str::to_string)
}

fn present(value: Option<&String>) -> bool {
    value.is_some_and(|value| !value.is_empty())
}

fn is_wsl(internals: &OpenInAppInternals) -> bool {
    if internals.platform != OpenInAppPlatform::Linux {
        return false;
    }
    present(internals.env.get("WSL_DISTRO_NAME")) || present(internals.env.get("WSL_INTEROP")) || {
        #[cfg(target_os = "linux")]
        {
            std::fs::read_to_string("/proc/sys/kernel/osrelease")
                .map(|release| release.to_ascii_lowercase().contains("microsoft"))
                .unwrap_or(false)
        }
        #[cfg(not(target_os = "linux"))]
        {
            false
        }
    }
}

/// Whether a native path handoff plausibly reaches a desktop. Linux requires
/// WSL or a display server; SSH/headless sessions do not offer desktop-only
/// launchers.
pub fn can_open_native_path(internals: &OpenInAppInternals) -> bool {
    match internals.platform {
        OpenInAppPlatform::Darwin | OpenInAppPlatform::Win32 => true,
        OpenInAppPlatform::Linux => {
            is_wsl(internals)
                || present(internals.env.get("DISPLAY"))
                || present(internals.env.get("WAYLAND_DISPLAY"))
        }
    }
}

async fn desktop_launcher(entry: &DesktopEntry, internals: &OpenInAppInternals) -> Option<String> {
    let candidate = entry
        .try_exec
        .clone()
        .or_else(|| exec_command(entry.exec.as_deref()))?;
    if candidate.starts_with('/') {
        return is_file(&candidate).then_some(candidate);
    }
    resolve_executable(&candidate, internals).await
}

fn launch(command: String, args: &[String]) -> OpenInAppLaunch {
    argv_with_path(command, args, PATH_TOKEN)
}

fn executable_icon(command: &str, internals: &OpenInAppInternals) -> Option<OpenInAppIconSource> {
    (internals.platform == OpenInAppPlatform::Win32).then(|| OpenInAppIconSource::Executable {
        path: command.into(),
    })
}

fn resolved_launch(
    launch: OpenInAppLaunch,
    fallback_launch: Option<OpenInAppLaunch>,
    icon: Option<OpenInAppIconSource>,
) -> OpenInAppResolvedLaunch {
    OpenInAppResolvedLaunch {
        launch,
        fallback_launch,
        icon,
    }
}

async fn command_stdout(command: &str, args: &[&str]) -> Option<String> {
    let output = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        tokio::process::Command::new(command)
            .args(args)
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .output(),
    )
    .await
    .ok()?
    .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

fn path_dirname(path: &Path) -> Option<&Path> {
    path.parent()
}

/// Resolve one locator to a verified executable/artifact launch. Registry and
/// host-command facts are supplied as parsed tables by the adapter boundary.
pub async fn resolve_locator(
    locator: &OpenInAppLocator,
    internals: &OpenInAppInternals,
    app_paths: &HashMap<String, String>,
    install_records: &[(String, Option<String>, Option<String>)],
) -> Option<OpenInAppResolvedLaunch> {
    match locator {
        OpenInAppLocator::Fixed { launch, icon_path } => {
            let icon = expand_candidate(icon_path, internals).map(|path| {
                if internals.platform == OpenInAppPlatform::Win32 {
                    OpenInAppIconSource::Executable { path }
                } else {
                    OpenInAppIconSource::AppBundle { path }
                }
            });
            Some(resolved_launch(launch.clone(), None, icon))
        }
        OpenInAppLocator::App { fs_names } => {
            for root in &internals.application_roots {
                for name in fs_names {
                    let path = root.join(name);
                    if is_dir(&path) {
                        let bundle = path.to_string_lossy().into_owned();
                        return Some(resolved_launch(
                            launch(
                                "open".into(),
                                &["-a".into(), bundle.clone(), PATH_TOKEN.into()],
                            ),
                            None,
                            Some(OpenInAppIconSource::AppBundle { path: bundle }),
                        ));
                    }
                }
            }
            None
        }
        OpenInAppLocator::Xcode => {
            let developer = command_stdout("xcode-select", &["-p"]).await?;
            let developer = PathBuf::from(developer.trim());
            let bundle = path_dirname(&developer)
                .and_then(path_dirname)?
                .to_path_buf();
            let bundle_text = bundle.to_string_lossy().into_owned();
            if !bundle_text.ends_with(".app") || !is_dir(&bundle) {
                return None;
            }
            Some(resolved_launch(
                launch("xed".into(), &[]),
                Some(launch("open".into(), &["-a".into(), bundle_text.clone()])),
                Some(OpenInAppIconSource::AppBundle { path: bundle_text }),
            ))
        }
        OpenInAppLocator::Cli {
            name,
            args,
            requires_desktop,
        } => {
            if *requires_desktop && !can_open_native_path(internals) {
                return None;
            }
            resolve_executable(name, internals).await.map(|command| {
                resolved_launch(
                    launch(command.clone(), args),
                    None,
                    executable_icon(&command, internals),
                )
            })
        }
        OpenInAppLocator::File { candidates, args } => candidates
            .iter()
            .filter_map(|candidate| expand_candidate(candidate, internals))
            .find(|candidate| is_file(candidate))
            .map(|command| {
                resolved_launch(
                    launch(command.clone(), args),
                    None,
                    executable_icon(&command, internals),
                )
            }),
        OpenInAppLocator::Scan {
            root,
            name_prefix,
            relative_launcher,
            args,
        } => scan_versioned_launcher(root, name_prefix, relative_launcher, internals)
            .await
            .map(|path| {
                let command = path.to_string_lossy().into_owned();
                resolved_launch(
                    launch(command.clone(), args),
                    None,
                    executable_icon(&command, internals),
                )
            }),
        OpenInAppLocator::AppPaths { exe, args } => app_paths
            .get(&exe.to_ascii_lowercase())
            .and_then(|value| expand_registry_value(value, internals))
            .filter(|candidate| is_file(candidate))
            .map(|command| {
                resolved_launch(
                    launch(command.clone(), args),
                    None,
                    Some(OpenInAppIconSource::Executable { path: command }),
                )
            }),
        OpenInAppLocator::InstallRecord {
            display_name_prefix,
            relative_launcher,
            args,
        } => {
            for (display, location, icon) in install_records {
                if !display.starts_with(display_name_prefix) {
                    continue;
                }
                let mut executable = None;
                if let Some(relative) = relative_launcher
                    && let Some(root) = location.as_ref().filter(|root| !root.is_empty())
                    && let Some(root) = expand_registry_value(root.trim_matches('"'), internals)
                {
                    let candidate = Path::new(&root)
                        .join(relative)
                        .to_string_lossy()
                        .into_owned();
                    if is_file(&candidate) {
                        executable = Some(candidate);
                    }
                }
                if executable.is_none() {
                    executable = icon.as_ref().and_then(|icon| {
                        let mut bare = icon.to_string();
                        if let Some((prefix, suffix)) = bare.rsplit_once(',')
                            && !suffix.is_empty()
                            && suffix.parse::<i32>().is_ok()
                        {
                            bare = prefix.to_string();
                        }
                        let bare = bare.trim_matches('"').trim();
                        let expanded = expand_registry_value(bare, internals)?;
                        (expanded.to_ascii_lowercase().ends_with(".exe") && is_file(&expanded))
                            .then_some(expanded)
                    });
                }
                if let Some(command) = executable {
                    return Some(resolved_launch(
                        launch(command.clone(), args),
                        None,
                        Some(OpenInAppIconSource::Executable { path: command }),
                    ));
                }
            }
            None
        }
        OpenInAppLocator::GithubDesktop { root } => {
            let root = expand_candidate(root, internals)?;
            let mut versions = Vec::new();
            let mut entries = tokio::fs::read_dir(&root).await.ok()?;
            while let Ok(Some(entry)) = entries.next_entry().await {
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.starts_with("app-") {
                    versions.push((name, entry.path()));
                }
            }
            versions.sort_by_key(|(name, _)| version_sort_key(name));
            for (_, directory) in versions.into_iter().rev() {
                let executable = directory.join("GitHubDesktop.exe");
                let cli = directory.join("resources/app/cli.js");
                if is_file(&executable) && is_file(&cli) {
                    let mut value = launch(
                        executable.to_string_lossy().into_owned(),
                        &[cli.to_string_lossy().into_owned(), "open".into()],
                    );
                    if let OpenInAppLaunch::Argv {
                        env, windows_hide, ..
                    } = &mut value
                    {
                        *env = Some(HashMap::from([("ELECTRON_RUN_AS_NODE".into(), "1".into())]));
                        *windows_hide = Some(true);
                    }
                    return Some(resolved_launch(
                        value,
                        None,
                        Some(OpenInAppIconSource::Executable {
                            path: executable.to_string_lossy().into_owned(),
                        }),
                    ));
                }
            }
            None
        }
        OpenInAppLocator::Desktop { desktop_id, args } => {
            let entry = find_desktop_entry(desktop_id, internals).await?;
            let launcher = desktop_launcher(&entry, internals).await?;
            Some(resolved_launch(launch(launcher, args), None, None))
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenInAppLaunchOutcome {
    Launched,
    Missing,
    Failed,
}

/// Substitute `{path}` in launch argv or append it when no arg carries the token.
pub fn launch_args(template: &[String], path: &str) -> Vec<String> {
    let mut args: Vec<String> = template
        .iter()
        .map(|arg| arg.replace(PATH_TOKEN, path))
        .collect();
    if !template.iter().any(|arg| arg.contains(PATH_TOKEN)) {
        args.push(path.into());
    }
    args
}

/// Launch a resolved application with primary/fallback behavior: fallback runs
/// only when the primary did not launch; `missing` means any attempted launcher
/// executable was absent.
pub async fn open_resolved_in_app(
    resolved: &OpenInAppResolvedLaunch,
    path: &str,
) -> OpenInAppLaunchOutcome {
    async fn run(launch: &OpenInAppLaunch, path: &str) -> OpenInAppLaunchOutcome {
        match launch {
            OpenInAppLaunch::ShellOpen => {
                match tokio::process::Command::new(if cfg!(target_os = "macos") {
                    "open"
                } else if cfg!(windows) {
                    "explorer.exe"
                } else {
                    "xdg-open"
                })
                .arg(path)
                .spawn()
                {
                    Ok(mut child) => {
                        if child
                            .wait()
                            .await
                            .map(|status| status.success())
                            .unwrap_or(false)
                        {
                            OpenInAppLaunchOutcome::Launched
                        } else {
                            OpenInAppLaunchOutcome::Failed
                        }
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                        OpenInAppLaunchOutcome::Missing
                    }
                    Err(_) => OpenInAppLaunchOutcome::Failed,
                }
            }
            OpenInAppLaunch::Argv {
                command,
                args,
                env,
                windows_hide,
            } => {
                let _windows_hide = windows_hide;
                if !Path::new(command).exists() && command.contains(['/', '\\']) {
                    return OpenInAppLaunchOutcome::Missing;
                }
                let mut cmd = tokio::process::Command::new(command);
                cmd.args(launch_args(args, path))
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null());
                if let Some(env) = env {
                    cmd.envs(env);
                }
                #[cfg(target_os = "windows")]
                if windows_hide == &Some(true) {
                    cmd.creation_flags(0x08000000);
                }
                match cmd.spawn() {
                    Ok(mut child) => {
                        // GUI launch success is intentionally decoupled from eventual exit;
                        // the short watch window only catches immediate failures.
                        match tokio::time::timeout(
                            std::time::Duration::from_millis(250),
                            child.wait(),
                        )
                        .await
                        {
                            Err(_) => OpenInAppLaunchOutcome::Launched,
                            Ok(Ok(status)) if status.success() => OpenInAppLaunchOutcome::Launched,
                            Ok(Ok(_)) => OpenInAppLaunchOutcome::Failed,
                            Ok(Err(_)) => OpenInAppLaunchOutcome::Failed,
                        }
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                        OpenInAppLaunchOutcome::Missing
                    }
                    Err(_) => OpenInAppLaunchOutcome::Failed,
                }
            }
        }
    }
    let primary = run(&resolved.launch, path).await;
    if primary == OpenInAppLaunchOutcome::Launched {
        return primary;
    }
    if let Some(fallback) = &resolved.fallback_launch {
        let fallback_outcome = run(fallback, path).await;
        if fallback_outcome == OpenInAppLaunchOutcome::Launched {
            return fallback_outcome;
        }
        if primary == OpenInAppLaunchOutcome::Missing
            || fallback_outcome == OpenInAppLaunchOutcome::Missing
        {
            return OpenInAppLaunchOutcome::Missing;
        }
        return OpenInAppLaunchOutcome::Failed;
    }
    primary
}

#[cfg(test)]
mod tests {
    use super::*;
    fn internals() -> OpenInAppInternals {
        OpenInAppInternals {
            platform: OpenInAppPlatform::Linux,
            ssh: false,
            application_roots: vec![],
            env: HashMap::from([("X".into(), "yes".into())]),
            home: PathBuf::from("/home/u"),
        }
    }
    #[test]
    fn expansion_rejects_unset_variable() {
        assert_eq!(
            expand_candidate("${X}/a", &internals()).as_deref(),
            Some("yes/a")
        );
        assert_eq!(expand_candidate("${NO}/a", &internals()), None);
        assert_eq!(
            expand_candidate("~/x", &internals()).as_deref(),
            Some("/home/u/x")
        );
    }
    #[test]
    fn registry_default_value_is_locale_independent() {
        let rows = parse_registry_dump("HKCU\\X\n    (默认)    REG_SZ    C:\\app.exe\n");
        assert_eq!(rows["HKCU\\X"]["(Default)"], "C:\\app.exe");
    }
    #[test]
    fn path_appends_without_token() {
        assert_eq!(
            launch_args(&["--new".into()], "/repo"),
            vec!["--new", "/repo"]
        );
        assert_eq!(
            launch_args(&["--cd={path}".into()], "/repo"),
            vec!["--cd=/repo"]
        );
    }

    #[test]
    fn catalog_order_and_key_launchers_match_oracle() {
        let catalog = open_in_app_catalog();
        let ids: Vec<&str> = catalog.iter().map(|app| app.id.as_str()).collect();
        assert_eq!(
            ids,
            vec![
                "finder",
                "explorer",
                "filemanager",
                "cursor",
                "vscode",
                "vscodeinsiders",
                "windsurf",
                "zed",
                "sublimetext",
                "xcode",
                "androidstudio",
                "intellij",
                "pycharm",
                "webstorm",
                "phpstorm",
                "goland",
                "rider",
                "rustrover",
                "fork",
                "sourcetree",
                "github",
                "tower",
                "gitkraken",
                "smartgit",
                "sublimemerge",
                "ghostty",
                "warp",
                "iterm",
                "kitty",
                "terminal",
                "windowsterminal",
                "gitbash",
                "gnometerminal",
                "konsole",
            ]
        );
        let filemanager = catalog.iter().find(|app| app.id == "filemanager").unwrap();
        assert!(matches!(
            filemanager.platforms[&OpenInAppPlatform::Linux].locators[0],
            OpenInAppLocator::Cli { ref name, ref args, requires_desktop: true }
                if name == "xdg-open" && args.is_empty()
        ));
        let terminal = catalog.iter().find(|app| app.id == "terminal").unwrap();
        assert!(matches!(
            &terminal.platforms[&OpenInAppPlatform::Darwin].locators[0],
            OpenInAppLocator::Fixed {
                launch: OpenInAppLaunch::Argv { command, args, .. },
                icon_path,
            } if command == "open"
                && args == &vec!["-a".to_string(), "Terminal".to_string()]
                && icon_path == "/System/Applications/Utilities/Terminal.app"
        ));
    }

    #[test]
    fn desktop_entry_parser_matches_oracle_fields() {
        let parsed = parse_desktop_entry(
            "# ignored\n[Desktop Entry]\nName=Zed\nExec=env FOO=bar zed %U\nTryExec=zed\nIcon=dev.zed.Zed\n[Desktop Action new]\nExec=bad\n",
        );
        assert_eq!(parsed.try_exec.as_deref(), Some("zed"));
        assert_eq!(parsed.icon.as_deref(), Some("dev.zed.Zed"));
        assert_eq!(exec_command(parsed.exec.as_deref()).as_deref(), Some("env"));
    }

    #[test]
    fn linux_desktop_availability_requires_display_or_wsl() {
        let mut host = internals();
        assert!(!can_open_native_path(&host));
        host.env.insert("DISPLAY".into(), ":0".into());
        assert!(can_open_native_path(&host));
        host.env.remove("DISPLAY");
        host.env.insert("WSL_DISTRO_NAME".into(), "Ubuntu".into());
        assert!(can_open_native_path(&host));
    }
}
