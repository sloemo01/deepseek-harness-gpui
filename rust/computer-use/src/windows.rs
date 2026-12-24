//! The Windows helper uses the same line protocol and host-owned consent as DSH.

use std::{
    io::{BufRead, Write},
    path::PathBuf,
    sync::Arc,
};

use cua_driver_sdk::{CuaDriver, DriverHostOptions};
use platform_windows::{diagnostics, win32};
use serde_json::{Value, json};
mod icons;
mod live;
use windows::{
    Win32::{
        Foundation::{CloseHandle, HANDLE},
        Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation},
        System::Threading::{
            GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_NAME_WIN32,
            PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
        },
    },
    core::PWSTR,
};

fn elevated() -> bool {
    let mut token = HANDLE::default();
    unsafe {
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut value = TOKEN_ELEVATION::default();
        let mut length = 0;
        let read = GetTokenInformation(
            token,
            TokenElevation,
            Some((&mut value as *mut TOKEN_ELEVATION).cast()),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut length,
        );
        let _ = CloseHandle(token);
        read.is_ok() && value.TokenIsElevated != 0
    }
}

fn status() -> Value {
    let ready = diagnostics::desktop_unavailable().is_none()
        && diagnostics::interactive_desktop_check().is_ok();
    json!({
        "platform": "windows", "sessionLocked": if ready {Some(false)} else {None},
        "captureAvailable": ready, "elevated": elevated(),
        "helper": {"name":"dsh-computer-use", "path":std::env::current_exe().ok()},
        "engine": {"name":"Cua Driver", "version":env!("DRIVER_VERSION")},
    })
}

fn process_path(pid: u32) -> Option<PathBuf> {
    let mut name = vec![0u16; 32768];
    let mut len = name.len() as u32;
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let result = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(name.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(process);
        result.ok()?;
    }
    use std::os::windows::ffi::OsStringExt;
    Some(std::ffi::OsString::from_wide(&name[..len as usize]).into())
}

fn application(request: &Value) -> Result<Value, String> {
    let pid = request["pid"]
        .as_u64()
        .and_then(|pid| u32::try_from(pid).ok());
    let id = request["windowId"].as_u64();
    let name = request["name"].as_str();
    if pid.is_none() && id.is_none() && name.is_none() {
        return Err("No application was named.".into());
    }
    let windows = win32::list_windows(pid);
    let mut candidates = windows
        .into_iter()
        .filter(|window| id.is_none_or(|id| window.hwnd == id))
        .map(|window| window.pid)
        .collect::<Vec<_>>();
    candidates.sort_unstable();
    candidates.dedup();
    let mut matches = candidates.into_iter().filter_map(|pid| {
        let path = process_path(pid)?;
        let exe = path.file_name()?.to_string_lossy();
        if let Some(name) = name
            && !exe.eq_ignore_ascii_case(name)
            && !path.to_string_lossy().eq_ignore_ascii_case(name)
            && !path
                .file_stem()?
                .to_string_lossy()
                .eq_ignore_ascii_case(name)
        {
            return None;
        }
        Some(json!({"name": exe, "path": path, "pid": pid}))
    });
    let found = matches
        .next()
        .ok_or("No application matches the requested window.")?;
    if matches.next().is_some() {
        return Err("More than one application matches. Select a window by process ID.".into());
    }
    Ok(found)
}

fn window_info(request: &Value) -> Value {
    let windows = win32::list_windows(None);
    let mut known = serde_json::Map::new();
    for id in request["windows"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_u64)
    {
        if let Some(window) = windows.iter().find(|window| window.hwnd == id) {
            let app = process_path(window.pid).and_then(|path| {
                path.file_name()
                    .map(|name| name.to_string_lossy().into_owned())
            });
            known.insert(
                id.to_string(),
                json!({"pid":window.pid, "app":app,
                "bounds":[window.x,window.y,window.width,window.height]}),
            );
        }
    }
    let top: Vec<Value> = request["points"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|point| {
            let (Some(x), Some(y)) = (point[0].as_f64(), point[1].as_f64()) else {
                return Value::Null;
            };
            windows
                .iter()
                .find(|window| {
                    window.is_on_screen
                        && !window.minimized
                        && (f64::from(window.x)..f64::from(window.x) + f64::from(window.width))
                            .contains(&x)
                        && (f64::from(window.y)..f64::from(window.y) + f64::from(window.height))
                            .contains(&y)
                })
                .map_or(Value::Null, |window| json!(window.hwnd))
        })
        .collect();
    json!({"windows":known,"top":top})
}

async fn handle(
    driver: &Arc<CuaDriver>,
    frames: &mut live::Frames,
    request: &Value,
) -> Result<Value, String> {
    match request["method"].as_str() {
        Some("tools") => {
            let tools = driver
                .list_tools_json()
                .await
                .map_err(|error| error.to_string())?;
            serde_json::from_str(&tools).map_err(|error| error.to_string())
        }
        Some("application") => application(request),
        Some("window_info") => Ok(window_info(request)),
        Some("live") => {
            let tool = request["tool"].as_str().ok_or("Missing Live View tool.")?;
            if let Some(reason) = diagnostics::desktop_unavailable() {
                return Err(reason.message().to_owned());
            }
            frames.deliver(driver, tool, &request["arguments"]).await
        }
        Some("call" | "preview") => {
            let tool = request["tool"]
                .as_str()
                .ok_or("A call must name its tool.")?;
            let args = &request["arguments"];
            let preview = request["method"] == "preview";
            if !preview {
                frames.clear_click();
            }
            if preview && (tool != "get_window_state" || args["session"] != "dsh-web-view"
                || !args["pid"].is_u64() || !args["window_id"].is_u64()) {
                return Err("A preview needs a specific window.".into());
            }
            if args.get("dsh_live_frame").is_some()
                || args.get("dsh_live_preview").is_some()
                || args.get("dsh_live_field").is_some()
                || args.get("dsh_live_press").is_some()
                || args["session"] == "dsh-live"
                || args["session"] == "dsh-live-field"
                || (!preview && args["session"] == "dsh-web-view")
                || args.get("screenshot_out_file").is_some()
            {
                return Err("This request contains fields reserved for the desktop.".into());
            }
            if !matches!(
                tool,
                "get_window_state"
                    | "list_apps"
                    | "list_windows"
                    | "get_app"
                    | "start_session"
                    | "get_session"
                    | "list_sessions"
                    | "end_session"
                    | "check_permissions"
                    | "click"
                    | "scroll"
                    | "drag"
                    | "press_key"
                    | "type_text"
                    | "set_value"
                    | "select_text"
            ) {
                return Err("This tool is unavailable in the Windows desktop helper.".into());
            }
            if matches!(
                tool,
                "click"
                    | "scroll"
                    | "drag"
                    | "press_key"
                    | "type_text"
                    | "set_value"
                    | "select_text"
            ) && (args["delivery_mode"] != "background"
                || !args["pid"].is_u64()
                || !args["window_id"].is_u64())
            {
                return Err(
                    "Windows input needs a specific window and background delivery.".into(),
                );
            }
            if let Some(reason) = diagnostics::desktop_unavailable() {
                return Err(reason.message().to_owned());
            }
            let mut arguments = args.clone();
            if preview && platform_windows::input::is_chromium_target_window(args["window_id"].as_u64().unwrap_or_default()) {
                arguments["dsh_live_preview"] = json!(true);
            }
            // The Windows driver returns native PNGs and has no format selector.
            if tool == "get_window_state" && arguments["screenshot_format"] == "jpeg" {
                arguments.as_object_mut().expect("object with format").remove("screenshot_format");
            }
            let result = driver
                .call_tool(tool.to_owned(), arguments.to_string())
                .await
                .map_err(|error| error.to_string())?;
            let response: Value = serde_json::from_str(&result.raw_json).map_err(|error| error.to_string())?;
            if preview {
                frames.record(args, &response);
            }
            Ok(response)
        }
        _ => Err("This desktop request is unavailable on Windows.".into()),
    }
}

fn serve() -> Result<(), String> {
    let driver = CuaDriver::try_create_for_host(DriverHostOptions {
        cursor: cursor_overlay::CursorConfig::default(),
        host_owns_permission_ux: true,
        host_bundle_id: None,
        claude_code_compatibility: false,
        prepare_desktop_environment: false,
        register_host_tools: None,
        authorization_host: None,
        activity_observer: None,
    })
    .map_err(|error| error.to_string())?;
    let runtime = tokio::runtime::Runtime::new().map_err(|error| error.to_string())?;
    let mut output = std::io::stdout().lock();
    let mut frames = live::Frames::default();
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let Ok(request) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        let Some(id) = request["id"].as_u64() else {
            continue;
        };
        let reply = match runtime.block_on(handle(&driver, &mut frames, &request)) {
            Ok(result) => json!({"id":id, "result":result}),
            Err(error) => json!({"id":id, "error":error}),
        };
        if writeln!(output, "{reply}")
            .and_then(|()| output.flush())
            .is_err()
        {
            break;
        }
    }
    let _ = runtime.block_on(driver.shutdown());
    Ok(())
}

pub fn main() -> i32 {
    match std::env::args().nth(1).as_deref() {
        Some("permissions") => {
            println!("{}", status());
            0
        }
        Some("icons") => {
            use base64::{Engine, engine::general_purpose::STANDARD};
            let mut icons = serde_json::Map::new();
            for path in std::env::args().skip(2) {
                if let Some(png) = icons::executable_png(&path) {
                    icons.insert(path, json!(format!("data:image/png;base64,{}", STANDARD.encode(png))));
                }
            }
            println!("{}", Value::Object(icons));
            0
        }
        Some("serve") => match serve() {
            Ok(()) => 0,
            Err(error) => {
                eprintln!("Computer use could not start: {error}");
                1
            }
        },
        _ => {
            eprintln!("usage: dsh-computer-use serve | permissions | icons PATH...");
            64
        }
    }
}
