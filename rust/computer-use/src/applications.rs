//! Which application a request would reach, for DSH's consent check.

use std::path::{Path, PathBuf};

use base64::Engine as _;
use objc2::encode::{Encode, Encoding};
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use platform_macos::{apps, control_center, windows};
use serde_json::{Map, Value, json};

/// Pixels on each side of an icon.
const ICON: f64 = 64.0;
/// Names an error lists.
const MOST_NAMED: usize = 6;

/// A process, a window, or the name, bundle ID or path of an application.
pub struct Selector<'a> {
    pid: Option<i64>,
    window_id: Option<i64>,
    name: Option<&'a str>,
}

impl<'a> Selector<'a> {
    pub fn new(request: &'a Value) -> Self {
        Self {
            pid: request["pid"].as_i64(),
            window_id: request["windowId"].as_i64(),
            name: request["name"].as_str(),
        }
    }
}

/// The single application `selector` names, as `{ bundleId, name, path, pid }`.
///
/// # Errors
/// Nothing or more than one application matches, or a window belongs to
/// another process than the one given with it.
pub fn find(selector: &Selector<'_>) -> Result<Value, String> {
    let mut pid = selector.pid.map(process).transpose()?;
    if let Some(id) = selector.window_id {
        let owner = u32::try_from(id)
            .ok()
            .and_then(windows::process_of_window)
            .ok_or_else(|| format!("There is no window {id}. List the windows again."))?;
        if pid.is_some_and(|pid| pid != owner) {
            return Err(format!(
                "Window {id} belongs to process {owner}, not to the process given."
            ));
        }
        pid = Some(owner);
    }
    match (pid, selector.name) {
        (Some(pid), _) => running(pid),
        (None, Some(name)) => installed(name),
        (None, None) => Err("No application was named.".into()),
    }
}

fn process(pid: i64) -> Result<i32, String> {
    i32::try_from(pid)
        .ok()
        .filter(|pid| *pid > 0)
        .ok_or_else(|| format!("{pid} is not a process ID."))
}

fn running(pid: i32) -> Result<Value, String> {
    let process = apps::get_app_name_for_pid(pid)
        .ok_or_else(|| format!("No application runs as process {pid}. List the windows again."))?;
    let path = apps::bundle_path_for_pid(pid).map(canonical);
    Ok(describe(path, apps::bundle_id_for_pid(pid), &process, Some(pid)))
}

/// The words of a name, and how many are left without a version at its end,
/// such as the year in `Adobe Photoshop 2026`.
fn words(name: &str) -> (Vec<String>, usize) {
    let words: Vec<String> = name
        .split(|c: char| !c.is_alphanumeric() && c != '.')
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect();
    let version = |word: &String| word == "beta" || word.chars().all(|c| c.is_ascii_digit() || c == '.');
    let named = words.iter().rposition(|word| !version(word)).map_or(words.len(), |last| last + 1);
    (words, named)
}

/// The application that `query` means without being its name: the same but
/// for a version, or else one that has its words in a row. `names` gives for
/// each the name people see and the one it calls itself; the answer is the
/// first. `Err` lists several.
fn nearly<'a>(query: &str, names: impl Iterator<Item = [&'a str; 2]>) -> Result<Option<&'a str>, Vec<&'a str>> {
    let (asked, bare) = words(query);
    if asked.is_empty() {
        return Ok(None);
    }
    let mut names: Vec<_> = names.collect();
    names.sort_unstable();
    names.dedup();
    // A version the agent gave has to be the application's.
    let same = |name: &str| {
        let (words, named) = words(name);
        words[..named] == asked[..bare] && (bare == asked.len() || named == words.len())
    };
    let within = |name: &str| words(name).0.windows(asked.len()).any(|part| part == asked);
    let tests: [&dyn Fn(&str) -> bool; 2] = [&same, &within];
    for test in tests {
        let mut near: Vec<_> = names.iter().filter(|both| both.iter().any(|name| test(name))).map(|both| both[0]).collect();
        near.dedup();
        match near.len() {
            0 => {}
            1 => return Ok(Some(near[0])),
            _ => return Err(near),
        }
    }
    Ok(None)
}

fn installed(query: &str) -> Result<Value, String> {
    let path = query.trim_end_matches('/');
    let all = apps::list_all_apps();
    let mut exact: Vec<_> = all
        .iter()
        .filter(|app| {
            app.name.eq_ignore_ascii_case(query)
                || shown(app).eq_ignore_ascii_case(query)
                || app.bundle_id.as_deref() == Some(control_center::BUNDLE_ID) && control_center::is_meant(query)
                || app.bundle_id.as_deref() == Some(query)
                || app.launch_path.as_deref() == Some(path)
        })
        .cloned()
        .collect();
    if exact.is_empty() {
        exact.extend(apps::app_at(path));
    }
    if exact.is_empty()
        && let Some(pid) = platform_macos::surface::process_meant(query)
    {
        return running(pid);
    }
    if exact.is_empty() {
        match nearly(query, all.iter().map(|app| [shown(app), app.name.as_str()])) {
            Ok(None) => {}
            Ok(Some(name)) => exact = all.iter().filter(|app| shown(app) == name).cloned().collect(),
            Err(several) => {
                let several = several.into_iter().take(MOST_NAMED).collect::<Vec<_>>().join(", ");
                return Err(format!("No application matches {query}. It could be one of these: {several}."));
            }
        }
    }
    let mut found: Vec<Value> = exact
        .into_iter()
        .map(|app| {
            let location = app.launch_path.map(|path| canonical(PathBuf::from(path)));
            describe(location, app.bundle_id, &app.name, app.running.then_some(app.pid))
        })
        .collect();
    // The running entry of an application comes before its installed one.
    found.sort_by_key(|app| app["pid"].is_null());
    let mut seen = Vec::new();
    found.retain(|app| {
        let identity = (app["bundleId"].clone(), app["path"].clone());
        let new = !seen.contains(&identity);
        seen.push(identity);
        new
    });
    match found.len() {
        0 => Err(format!("No application matches {query}. Call list_apps for the exact names.")),
        1 => Ok(found.remove(0)),
        _ => Err(several(query, &found)),
    }
}

/// Refuse a name that several applications have, such as two versions of one,
/// with the paths that tell them apart.
fn several(query: &str, found: &[Value]) -> String {
    let paths: Vec<_> = found.iter().filter_map(|app| app["path"].as_str()).take(MOST_NAMED).collect();
    let which = match paths.is_empty() {
        true => "Use the bundle ID or path from list_apps.".into(),
        false => format!("Name the one you mean by its path: {}.", paths.join(", ")),
    };
    format!("{} applications match {query}. {which}", found.len())
}

/// The name people see for an application, see [`describe`].
fn shown(app: &apps::AppInfo) -> &str {
    let bundle = app.launch_path.as_deref().map(Path::new).and_then(Path::file_stem);
    bundle.and_then(|name| name.to_str()).unwrap_or(&app.name)
}

/// The name people see is the bundle's; a process can be called something
/// else, such as `Electron`.
fn describe(path: Option<PathBuf>, bundle: Option<String>, process: &str, pid: Option<i32>) -> Value {
    let shown = match bundle.as_deref() {
        Some(control_center::BUNDLE_ID) => Some(control_center::NAME),
        _ => path.as_deref().and_then(Path::file_stem).and_then(|name| name.to_str()),
    };
    json!({ "bundleId": bundle, "name": shown.unwrap_or(process), "path": path, "pid": pid })
}

/// One location for an application that is reachable through links, as Safari is.
fn canonical(path: PathBuf) -> PathBuf {
    path.canonicalize().unwrap_or(path)
}

/// The application macOS checks this process's permissions against: the one
/// that started it.
pub fn responsible() -> Option<Value> {
    unsafe extern "C" {
        fn responsibility_get_pid_responsible_for_pid(pid: i32) -> i32;
    }
    let pid = unsafe { responsibility_get_pid_responsible_for_pid(std::process::id() as i32) };
    (pid > 0).then(|| running(pid).ok()).flatten().filter(|app| app["path"].is_string())
}

/// PNG data URLs of the icons of the files at `paths`, by path.
pub fn icons(paths: &[String]) -> Value {
    let icons = paths
        .iter()
        .filter(|path| Path::new(path).exists())
        .filter_map(|path| Some((path.clone(), Value::String(icon(path)?))))
        .collect::<Map<_, _>>();
    Value::Object(icons)
}

#[repr(C)]
struct Size {
    width: f64,
    height: f64,
}

unsafe impl Encode for Size {
    const ENCODING: Encoding = Encoding::Struct("CGSize", &[f64::ENCODING, f64::ENCODING]);
}

#[repr(C)]
struct Rect {
    x: f64,
    y: f64,
    size: Size,
}

unsafe impl Encode for Rect {
    const ENCODING: Encoding = Encoding::Struct(
        "CGRect",
        &[Encoding::Struct("CGPoint", &[f64::ENCODING, f64::ENCODING]), Size::ENCODING],
    );
}

fn icon(path: &str) -> Option<String> {
    /// `NSBitmapImageFileTypePNG`.
    const PNG: usize = 4;
    let path = std::ffi::CString::new(path).ok()?;
    // Messages to nil answer nil, so one check at the end covers each step.
    let png = objc2::rc::autoreleasepool(|_| unsafe {
        let path: *mut AnyObject = msg_send![class!(NSString), stringWithUTF8String: path.as_ptr()];
        let workspace: *mut AnyObject = msg_send![class!(NSWorkspace), sharedWorkspace];
        let icon: *mut AnyObject = msg_send![workspace, iconForFile: path];
        let blank: *mut AnyObject = msg_send![class!(NSBitmapImageRep), alloc];
        let space: *mut AnyObject = msg_send![class!(NSString), stringWithUTF8String: c"NSDeviceRGBColorSpace".as_ptr()];
        let bitmap: *mut AnyObject = msg_send![blank,
            initWithBitmapDataPlanes: std::ptr::null_mut::<*mut u8>(),
            pixelsWide: ICON as isize,
            pixelsHigh: ICON as isize,
            bitsPerSample: 8isize,
            samplesPerPixel: 4isize,
            hasAlpha: true,
            isPlanar: false,
            colorSpaceName: space,
            bytesPerRow: 0isize,
            bitsPerPixel: 0isize];
        let bitmap: *mut AnyObject = msg_send![bitmap, autorelease];
        let context: *mut AnyObject =
            msg_send![class!(NSGraphicsContext), graphicsContextWithBitmapImageRep: bitmap];
        let _: () = msg_send![class!(NSGraphicsContext), saveGraphicsState];
        let _: () = msg_send![class!(NSGraphicsContext), setCurrentContext: context];
        let all = Rect { x: 0.0, y: 0.0, size: Size { width: ICON, height: ICON } };
        let _: () = msg_send![icon, drawInRect: all];
        let _: () = msg_send![class!(NSGraphicsContext), restoreGraphicsState];
        let options: *mut AnyObject = msg_send![class!(NSDictionary), dictionary];
        let data: *mut AnyObject =
            msg_send![bitmap, representationUsingType: PNG, properties: options];
        if data.is_null() {
            return None;
        }
        let length: usize = msg_send![data, length];
        let bytes: *const std::ffi::c_void = msg_send![data, bytes];
        Some(std::slice::from_raw_parts(bytes.cast::<u8>(), length).to_vec())
    })?;
    Some(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(png)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_without_its_version_or_maker_means_the_only_application_with_it() {
        let names = [
            "Adobe After Effects 2026",
            "Adobe After Effects Render Engine 2026",
            "Adobe Photoshop 2026",
            "Google Chrome",
            "T3 Code (Beta)",
            "Visual Studio Code",
            "Notes",
        ];
        let near = |query: &str| nearly(query, names.into_iter().map(|name| [name, name]));
        assert_eq!(near("Adobe Photoshop"), Ok(Some("Adobe Photoshop 2026")));
        assert_eq!(near("photoshop"), Ok(Some("Adobe Photoshop 2026")));
        assert_eq!(near("Chrome"), Ok(Some("Google Chrome")));
        assert_eq!(near("T3 Code"), Ok(Some("T3 Code (Beta)")));
        assert_eq!(near("Adobe After Effects"), Ok(Some("Adobe After Effects 2026")));
        assert_eq!(near("Code"), Err(vec!["T3 Code (Beta)", "Visual Studio Code"]));
        // Another version is another application.
        assert_eq!(near("Adobe Photoshop 2024"), Ok(None));
        assert_eq!(near("Shop"), Ok(None));
        assert_eq!(near("Note"), Ok(None));
        assert_eq!(near(""), Ok(None));
        // An application can call itself something else than people see.
        let both = || [["Adobe Paint 2026", "Paint"], ["Adobe Paint 2026", "Paint"], ["Notes", "Notes"]].into_iter();
        assert_eq!(nearly("Adobe Paint", both()), Ok(Some("Adobe Paint 2026")));
        assert_eq!(nearly("Paint 2026", both()), Ok(Some("Adobe Paint 2026")));
        assert_eq!(nearly("Paint", both()), Ok(Some("Adobe Paint 2026")));
    }

    #[test]
    fn the_desktops_window_is_finders() {
        use platform_macos::surface;
        // Nobody is logged in where there is no Finder.
        let Some(finder) = surface::process_meant("Desktop") else { return };
        for window in surface::desktops(finder) {
            let id = window.window_id;
            for asked in [json!({ "windowId": id }), json!({ "pid": finder, "windowId": id })] {
                let found = find(&Selector::new(&asked)).unwrap();
                assert_eq!((found["bundleId"].as_str(), found["pid"].as_i64()), (Some("com.apple.finder"), Some(finder.into())));
            }
            assert!(find(&Selector::new(&json!({ "pid": std::process::id(), "windowId": id }))).is_err());
        }
    }

    #[test]
    fn an_application_outside_the_usual_folders_is_found_by_its_path() {
        let folder = std::env::temp_dir().join(format!("dsh-app-at-{}", std::process::id()));
        let bundle = folder.join("Orbit.app");
        std::fs::create_dir_all(bundle.join("Contents")).unwrap();
        let path = bundle.to_str().unwrap();
        assert!(installed(path).is_err());
        let info = r#"<?xml version="1.0" encoding="UTF-8"?><plist version="1.0"><dict>
            <key>CFBundleIdentifier</key><string>com.example.orbit</string><key>CFBundleName</key><string>Orbit</string></dict></plist>"#;
        std::fs::write(bundle.join("Contents/Info.plist"), info).unwrap();
        let found = installed(&format!("{path}/")).unwrap();
        assert_eq!((found["bundleId"].as_str(), found["name"].as_str()), (Some("com.example.orbit"), Some("Orbit")));
        assert_eq!(found["path"].as_str(), bundle.canonicalize().unwrap().to_str());
        assert!(found["pid"].is_null());
        assert!(installed("Orbit").is_err());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_name_of_two_versions_is_answered_with_their_paths() {
        let version = |year: &str| json!({ "bundleId": "com.example.paint", "name": "Paint", "path": format!("/Applications/Paint {year}.app"), "pid": null });
        assert_eq!(
            several("Paint", &[version("2026"), version("2027")]),
            "2 applications match Paint. Name the one you mean by its path: /Applications/Paint 2026.app, /Applications/Paint 2027.app."
        );
        let running = json!({ "bundleId": null, "name": "Paint", "path": null, "pid": 7 });
        assert_eq!(several("Paint", &[running.clone(), running]), "2 applications match Paint. Use the bundle ID or path from list_apps.");
    }
}
