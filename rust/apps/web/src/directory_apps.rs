//! The applications offered for a directory: the installed entries of the
//! open-in-app catalog, in catalog order.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use base64::Engine as _;
use dsh_host_open_in_app::units::u007b::{
    OpenInAppApp, OpenInAppIconSource, OpenInAppInternals, OpenInAppLaunchOutcome,
    OpenInAppLocator, OpenInAppResolvedLaunch, open_in_app_catalog, open_resolved_in_app,
    resolve_locator,
};
use serde_json::{Value, json};

#[cfg(windows)]
use dsh_host_open_in_app::units::u007b::{
    IconExtractor, OpenInAppHooks, read_registry_view, resolve_launch, resolve_with_view,
};

const ICON_TIMEOUT: Duration = Duration::from_secs(5);

/// Icon data URLs by bundle path; `None` records a bundle without a usable icon.
static ICONS: LazyLock<Mutex<HashMap<PathBuf, Option<String>>>> = LazyLock::new(Mutex::default);

async fn resolve(
    app: &OpenInAppApp,
    internals: &OpenInAppInternals,
) -> Option<OpenInAppResolvedLaunch> {
    #[cfg(windows)]
    return resolve_launch(app, &OpenInAppHooks::process(internals.clone()), internals, 1500).await;
    #[cfg(not(windows))]
    {
        let spec = app.platforms.get(&internals.platform)?;
        for locator in &spec.locators {
            let Some(launch) = resolve_locator(locator, internals, &HashMap::new(), &[]).await else {
                continue;
            };
            let bundle = match (locator, &launch) {
                (OpenInAppLocator::Fixed { icon_path, .. }, _) => Some(icon_path.clone()),
                // Xcode launches through `xed`, whose argv carries only the path, so
                // its bundle comes from the selected developer directory instead.
                (OpenInAppLocator::Xcode, _) => developer_bundle().await,
                (
                    OpenInAppLocator::App { .. },
                    dsh_host_open_in_app::units::u007b::OpenInAppLaunch::Argv { args, .. },
                ) => args.get(1).cloned(),
                _ => None,
            };
            return Some(OpenInAppResolvedLaunch {
                launch,
                fallback_launch: None,
                icon: bundle.map(|path| OpenInAppIconSource::AppBundle { path }),
            });
        }
        None
    }
}

/// The Xcode bundle the selected developer directory names, as `xcode-select`
/// reports it: `<bundle>.app/Contents/Developer`.
async fn developer_bundle() -> Option<String> {
    let developer = output("xcode-select", &["-p".as_ref()]).await?;
    let developer = String::from_utf8(developer).ok()?;
    let bundle = Path::new(developer.trim()).parent()?.parent()?.to_path_buf();
    (bundle.extension().is_some_and(|extension| extension == "app") && bundle.is_dir())
        .then(|| bundle.to_string_lossy().into_owned())
}

async fn output(command: &str, args: &[&std::ffi::OsStr]) -> Option<Vec<u8>> {
    let run = tokio::process::Command::new(command)
        .args(args)
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true)
        .output();
    let output = tokio::time::timeout(ICON_TIMEOUT, run).await.ok()?.ok()?;
    output.status.success().then_some(output.stdout)
}

/// The bundle's declared `.icns`, else the first one in its resources.
async fn bundle_icns(bundle: &Path) -> Option<PathBuf> {
    let resources = bundle.join("Contents/Resources");
    let plist = bundle.join("Contents/Info.plist");
    let declared = output(
        "plutil",
        &[
            "-convert".as_ref(),
            "json".as_ref(),
            "-o".as_ref(),
            "-".as_ref(),
            plist.as_os_str(),
        ],
    )
    .await
    .and_then(|json| serde_json::from_slice::<Value>(&json).ok())
    .and_then(|plist| plist["CFBundleIconFile"].as_str().map(str::to_owned))
    .filter(|name| !name.is_empty())
    .map(|name| {
        if name.ends_with(".icns") {
            name
        } else {
            format!("{name}.icns")
        }
    });
    let icns = match declared {
        Some(name) => resources.join(name),
        None => std::fs::read_dir(&resources)
            .ok()?
            .flatten()
            .map(|entry| entry.path())
            .find(|path| path.extension().is_some_and(|ext| ext == "icns"))?,
    };
    icns.is_file().then_some(icns)
}

async fn bundle_icon(bundle: &str) -> Option<String> {
    let bundle = PathBuf::from(bundle);
    if let Some(known) = ICONS.lock().ok()?.get(&bundle) {
        return known.clone();
    }
    let icon = async {
        let icns = bundle_icns(&bundle).await?;
        let work = tempfile::tempdir().ok()?;
        let png = work.path().join("icon.png");
        output(
            "sips",
            &[
                "-s".as_ref(),
                "format".as_ref(),
                "png".as_ref(),
                "-Z".as_ref(),
                "32".as_ref(),
                icns.as_os_str(),
                "--out".as_ref(),
                png.as_os_str(),
            ],
        )
        .await?;
        let bytes = std::fs::read(&png).ok()?;
        Some(format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(bytes)
        ))
    }
    .await;
    ICONS.lock().ok()?.insert(bundle, icon.clone());
    icon
}

/// The installed catalog entries. `name` is the catalog id, which clients turn
/// into localized text; `catalog` marks such entries.
pub async fn applications() -> Value {
    let internals = OpenInAppInternals::default();
    #[cfg(windows)]
    let hooks = OpenInAppHooks::process(internals.clone());
    #[cfg(windows)]
    let registry = read_registry_view(&hooks, &internals, 1500).await;
    #[cfg(windows)]
    let extractor = IconExtractor::new(hooks.clone(), ICON_TIMEOUT.as_millis() as u64);
    let mut rows = Vec::new();
    for app in open_in_app_catalog() {
        #[cfg(windows)]
        let resolved = resolve_with_view(&app, &hooks, &internals, &registry, 1500).await;
        #[cfg(not(windows))]
        let resolved = resolve(&app, &internals).await;
        let Some(resolved) = resolved else {
            continue;
        };
        let icon = match &resolved.icon {
            Some(OpenInAppIconSource::AppBundle { path }) => bundle_icon(path).await,
            #[cfg(windows)]
            Some(OpenInAppIconSource::Executable { path }) => {
                let key = PathBuf::from(path);
                let cached = ICONS.lock().unwrap().get(&key).cloned();
                if let Some(icon) = cached {
                    icon
                } else {
                    let icon = extractor.extract(&app, &resolved).await.map(|image| {
                        format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(image.bytes))
                    });
                    ICONS.lock().unwrap().insert(key, icon.clone());
                    icon
                }
            }
            _ => None,
        };
        rows.push(json!({
            "id": app.id,
            "name": app.id,
            "default": rows.is_empty(),
            "icon": icon,
            "catalog": true,
        }));
    }
    Value::Array(rows)
}

/// Open a directory in one installed catalog entry.
pub async fn open(path: &str, application: &str) -> Result<(), String> {
    let internals = OpenInAppInternals::default();
    let catalog = open_in_app_catalog();
    let app = catalog
        .iter()
        .find(|app| app.id == application)
        .ok_or("Application is not in the directory catalog")?;
    let resolved = resolve(app, &internals)
        .await
        .ok_or("Application is not installed")?;
    match open_resolved_in_app(&resolved, path).await {
        OpenInAppLaunchOutcome::Launched => Ok(()),
        OpenInAppLaunchOutcome::Missing => Err("Application is not installed".to_owned()),
        OpenInAppLaunchOutcome::Failed => Err("Application did not start".to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::{applications, open};

    #[tokio::test]
    async fn rejects_an_application_outside_the_catalog() {
        assert!(open("/tmp", "/Applications/Books.app").await.is_err());
    }

    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn lists_the_file_manager_first_as_the_default() {
        let rows = applications().await;
        let rows = rows.as_array().map(Vec::as_slice).unwrap_or_default();
        assert_eq!(rows.first().map(|row| &row["id"]), Some(&"finder".into()));
        assert_eq!(rows.iter().filter(|row| row["default"] == true).count(), 1);
        assert!(rows.iter().any(|row| row["id"] == "terminal"));
    }
}
