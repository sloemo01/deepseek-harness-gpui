//! The request loop and the one-shot permission commands.

use std::collections::HashMap;
use std::io::{BufRead as _, Write as _};
use std::sync::mpsc::SyncSender;
use std::sync::{Arc, LazyLock, Mutex};

use base64::Engine as _;
use cua_driver_core::batch_progress;
use cua_driver_core::batch_stop::Stop;
use cua_driver_core::image_utils::CapturedImage;
use cua_driver_core::stage_times;
use cua_driver_sdk::{CuaDriver, DriverHostOptions};
use serde_json::{Value, json};
use tokio::runtime::Runtime;
use tokio::task::AbortHandle;

use crate::applications;

/// False when the host turned the performance changes off; the driver's
/// default cursor and drag path are used instead.
fn performance() -> bool {
    std::env::var_os("DSH_CU_PERFORMANCE").is_none_or(|value| value != "0")
}

/// Only the overlay's travel, not physical drag cadence or application waits.
/// The input path enqueues the target and never waits for a display frame.
fn cursor_config() -> cursor_overlay::CursorConfig {
    if !performance() {
        return cursor_overlay::CursorConfig { pointer_art: true, ..Default::default() };
    }
    let mut cursor = cursor_overlay::CursorConfig { low_latency: true, pointer_art: true, ..Default::default() };
    let motion = &mut cursor.motion;
    motion.timing = cursor_overlay::MotionTiming::Fixed;
    motion.glide_duration_ms = 8.0;
    motion.arc_size = 0.0;
    motion.spring = 1.0;
    motion.dwell_after_click_ms = 0.0;
    motion.effects.trail = Some(false);
    motion.effects.glow = Some(false);
    motion.effects.magnet = Some(false);
    motion.effects.ripple = Some(false);
    motion.effects.squish = Some(false);
    cursor
}

/// A request that can still be stopped.
struct Running {
    stop: Stop,
    /// A single driver call, which ends when its task does. Batches and work
    /// on other threads watch `stop` themselves and still answer.
    task: Option<AbortHandle>,
}

/// Requests that can still be stopped, by id.
static RUNNING: LazyLock<Mutex<HashMap<u64, Running>>> = LazyLock::new(Mutex::default);

/// Note a request that watches its stop itself. [`finish`] answers it.
fn stoppable(id: u64) -> Stop {
    let stop = Stop::default();
    RUNNING.lock().unwrap().insert(id, Running { stop: stop.clone(), task: None });
    stop
}

/// Answer a request that could be stopped, once.
pub(crate) fn finish(id: u64, result: Result<Value, String>) {
    if RUNNING.lock().unwrap().remove(&id).is_some() {
        reply(id, result);
    }
}

/// `cancel` ends a request whose answer nobody waits for. `stop` ends one
/// that still reports: a batch after the step in progress, or inside it with
/// `"now": true`.
fn end(id: u64, request: &Value) {
    let mut running = RUNNING.lock().unwrap();
    let Some(call) = running.get(&id) else { return };
    let cancel = request["method"] == "cancel";
    if cancel || request["now"] == true {
        call.stop.now();
        // A cancelled call ends with its task, a batch also.
        if let Some(task) = &call.task {
            task.abort();
            running.remove(&id);
            drop(running);
            reply(id, Err("cancelled".into()));
        }
    } else {
        call.stop.after_step();
    }
}

pub fn main() -> i32 {
    // `launch_app` opens applications through a copy of this program that
    // carries only the launch environment.
    if let Some(code) = platform_macos::apps::launch_helper::run_launch_helper_if_requested() {
        return code;
    }
    if let Some(code) = platform_macos::permissions::gate::run_permission_probe_if_requested() {
        return code;
    }
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match arguments.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["serve"] => serve(),
        // macOS caches a negative Screen Recording answer for the life of a
        // process, so each check runs in a new one.
        ["permissions"] => print_permissions(),
        ["request", permission @ ("accessibility" | "screenRecording")] => {
            request(permission);
            print_permissions()
        }
        ["icons", ..] => {
            println!("{}", applications::icons(&arguments[1..]));
            0
        }
        _ => {
            eprintln!(
                "usage: dsh-computer-use serve | permissions | request accessibility|screenRecording | icons PATH..."
            );
            64
        }
    }
}

fn print_permissions() -> i32 {
    let status = cua_driver_sdk::current_mac_os_permission_status();
    println!(
        "{}",
        json!({
            "accessibility": status.accessibility,
            "screenRecording": status.screen_recording,
            "application": applications::responsible(),
            "engine": { "name": "Cua Driver", "version": env!("DRIVER_VERSION") },
        })
    );
    0
}

/// Show the macOS prompt for one permission. Only the user's click in DSH's
/// permission page reaches this command.
fn request(permission: &str) {
    if permission == "accessibility" {
        platform_macos::permissions::status::request_accessibility();
    } else {
        platform_macos::permissions::status::request_screen_recording();
    }
}

/// Serve requests until standard input closes. The main thread draws the
/// agent's cursor, which AppKit allows only there.
pub fn serve() -> i32 {
    let (ready, started) = std::sync::mpsc::sync_channel(1);
    std::thread::spawn(move || {
        let code = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| answer(&ready)));
        std::process::exit(code.unwrap_or(101));
    });
    if started.recv().is_ok() {
        platform_macos::cursor::overlay::run_on_main_thread();
    }
    // The thread above ends the process.
    loop {
        std::thread::park();
    }
}

pub(crate) fn answer(ready: &SyncSender<()>) -> i32 {
    platform_macos::capture::treat_as_host_owned();
    let driver = match CuaDriver::try_create_for_host(DriverHostOptions {
        cursor: cursor_config(),
        host_owns_permission_ux: true,
        host_bundle_id: None,
        claude_code_compatibility: false,
        prepare_desktop_environment: true,
        register_host_tools: None,
        authorization_host: None,
        activity_observer: None,
    }) {
        Ok(driver) => driver,
        Err(error) => {
            eprintln!("computer use could not start: {error}");
            return 1;
        }
    };
    let runtime = Runtime::new().expect("an asynchronous runtime");
    // A batch that gave the keyboard back does not take it from a user who
    // started typing.
    cua_driver_core::desktop_state::set_user_input_clock(|| {
        platform_macos::focus_arbiter::user_activity().since_last_input
    });
    let mut streams = crate::stream::Streams::default();
    let parks = Arc::new(std::sync::Mutex::new(crate::park::Parks::default()));
    _ = ready.send(());
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let request: Value = match serde_json::from_str(&line) {
            Ok(request) => request,
            Err(error) => {
                eprintln!("an unreadable request: {error}");
                continue;
            }
        };
        let Some(id) = request["id"].as_u64() else { continue };
        // Live View input keeps the order it arrives in.
        if request["method"] == "stream" {
            streams.handle(id, &request, stoppable(id));
            continue;
        }
        // Parking waits for windows to move; one request at a time.
        if request["method"] == "park" {
            let (parks, stop) = (parks.clone(), stoppable(id));
            runtime.spawn_blocking(move || finish(id, parks.lock().unwrap().handle(&request, &stop)));
            continue;
        }
        // Under full control the window the agent works in stays active
        // between its actions.
        if request["method"] == "keep_front" {
            platform_macos::input::skylight::set_keep_front(request["keep"] == true);
            reply(id, Ok(json!({})));
            continue;
        }
        // How long the person has left the keyboard and mouse alone.
        if request["method"] == "user_activity" {
            reply(id, Ok(user_activity()));
            continue;
        }
        // The border and hint on the window the agent works in.
        if request["method"] == "window_hint" {
            platform_macos::cursor::window_hint::request(&request);
            reply(id, Ok(json!({})));
            continue;
        }
        // Mission Control, Spaces, Spotlight, system shortcuts and the special
        // keys, for an agent with full control. It reports whether the screen
        // changed within a second.
        if request["method"] == "system_gesture" || request["method"] == "system_key" {
            let stop = stoppable(id);
            runtime.spawn_blocking(move || {
                use platform_macos::system_gesture as system;
                let name = request["name"].as_str().unwrap_or_default();
                let keys: Vec<&str> =
                    request["keys"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
                let before = screen();
                if stop.asked_now() {
                    return finish(id, Err(NOT_SENT.into()));
                }
                // A switch made on purpose: no earlier action undoes it.
                platform_macos::focus_arbiter::note_intentional();
                let pressed = match request["method"].as_str() {
                    Some("system_gesture") => system::perform(name),
                    _ if !keys.is_empty() => system::combination(&keys),
                    _ => system::special_key(name),
                };
                let made = pressed.map(|()| {
                    let changed = (0..10)
                        .map_while(|_| stop.wait_blocking(std::time::Duration::from_millis(100)).then(screen))
                        .any(|now| now != before);
                    json!({ "changed": changed, "stopped": stop.asked_now() })
                });
                finish(id, made);
            });
            continue;
        }
        // Strokes are about to be drawn in a window: start its pictures now.
        if request["method"] == "watch" {
            reply(id, crate::follow::prepare(&request));
            continue;
        }
        // Where windows are now, and which one is on top at given points.
        if request["method"] == "window_info" {
            reply(id, Ok(window_info(&request)));
            continue;
        }
        if request["method"] == "cancel" || request["method"] == "stop" {
            end(id, &request);
            continue;
        }
        let (driver, stop) = (driver.clone(), Stop::default());
        // A batch reports the steps that ran when it is stopped.
        let batch = request["method"] == "call" && request["tool"] == "run_steps";
        let own = stop.clone();
        // Hold the map while the task starts, so that it cannot finish first.
        let mut running = RUNNING.lock().unwrap();
        let task = runtime.spawn(async move {
            let result = own.scope(handle(&driver, request)).await;
            // A cancelled call has already been answered.
            finish(id, result);
        });
        running.insert(id, Running { stop, task: (!batch).then(|| task.abort_handle()) });
    }
    // A gesture in progress ends too. Then release what streams still hold,
    // and put parked windows back.
    for call in RUNNING.lock().unwrap().values() {
        call.stop.now();
    }
    drop(streams);
    drop(runtime.block_on(async {
        parks.lock().unwrap().handle(&json!({ "action": "restore_all" }), &Stop::default())
    }));
    _ = runtime.block_on(driver.shutdown());
    0
}

/// Ages in milliseconds of the person's last key, mouse button or scroll, and
/// pointer movement.
fn user_activity() -> Value {
    let activity = platform_macos::focus_arbiter::user_activity();
    let (key, mouse) = platform_macos::focus_arbiter::key_and_mouse_ages();
    let ms = |age: Option<std::time::Duration>| age.map(|age| age.as_millis() as u64);
    json!({
        "button_held": activity.button_held,
        "key_ms": ms(key),
        "mouse_ms": ms(mouse),
        "pointer_ms": ms(activity.since_pointer_motion),
    })
}

/// What a request is told that was stopped before it did anything.
pub(crate) const NOT_SENT: &str = "stopped before anything was sent";

/// The windows on screen and where they are, to tell whether a system
/// gesture changed anything.
fn screen() -> Vec<(u32, i32, [i64; 4])> {
    platform_macos::windows::aimed_windows(&[])
        .into_iter()
        .map(|window| {
            let bounds = &window.bounds;
            let side = |value: f64| value.round() as i64;
            (window.window_id, window.layer, [side(bounds.x), side(bounds.y), side(bounds.width), side(bounds.height)])
        })
        .collect()
}

/// The named windows that are on screen now, with their process,
/// application and frame in points, and for each point `[x, y]` the window
/// a press there would reach: the frontmost ordinary window, dialog or named
/// window under it, `null` when there is none. The Dock, the menu bar and
/// overlays above them, such as DSH's glow, are not counted. `prompts: true`
/// adds the frames of the security and consent prompts on screen.
pub(crate) fn window_info(request: &Value) -> Value {
    let named: Vec<u32> = request["windows"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|window| window.as_u64()?.try_into().ok())
        .collect();
    let windows = platform_macos::windows::aimed_windows(&named);
    let mut known = serde_json::Map::new();
    for wanted in request["windows"].as_array().into_iter().flatten().filter_map(Value::as_u64) {
        if let Some(window) = windows.iter().find(|window| u64::from(window.window_id) == wanted) {
            let bounds = &window.bounds;
            known.insert(
                wanted.to_string(),
                json!({
                    "pid": window.pid, "app": window.app_name,
                    "bounds": [bounds.x, bounds.y, bounds.width, bounds.height],
                }),
            );
        }
    }
    let top: Vec<Value> = request["points"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|point| {
            let (Some(x), Some(y)) = (point[0].as_f64(), point[1].as_f64()) else { return Value::Null };
            windows
                .iter()
                .filter(|window| (0..20).contains(&window.layer) || named.contains(&window.window_id))
                .filter(|window| window.z_index.is_some())
                .filter(|window| {
                    let bounds = &window.bounds;
                    (bounds.x..bounds.x + bounds.width).contains(&x)
                        && (bounds.y..bounds.y + bounds.height).contains(&y)
                })
                .max_by_key(|window| window.z_index)
                .map_or(Value::Null, |window| json!(window.window_id))
        })
        .collect();
    let mut info = json!({ "windows": known, "top": top });
    if request["prompts"] == true {
        info["prompts"] = json!(platform_macos::security_prompt::prompt_frames());
    }
    info
}

/// Where a screen point falls in one window, as fractions of its frame, for
/// the host's Live View of that window. `None` outside the window.
fn pointer_in(window: u32, x: f64, y: f64) -> Option<Value> {
    let bounds = platform_macos::windows::aimed_windows(&[window])
        .into_iter()
        .find(|info| info.window_id == window)?
        .bounds;
    fraction(x, y, (bounds.x, bounds.y, bounds.width, bounds.height))
        .map(|(fx, fy)| json!({ "window_id": window, "x": fx, "y": fy }))
}

fn fraction(x: f64, y: f64, (left, top, width, height): (f64, f64, f64, f64)) -> Option<(f64, f64)> {
    if !(width > 0.0 && height > 0.0) {
        return None;
    }
    let (fx, fy) = ((x - left) / width, (y - top) / height);
    ((0.0..1.0).contains(&fx) && (0.0..1.0).contains(&fy)).then_some((fx, fy))
}

pub(crate) fn reply(id: u64, result: Result<Value, String>) {
    let line = match result {
        Ok(result) => json!({ "id": id, "result": result }),
        Err(error) => json!({ "id": id, "error": error }),
    };
    say(&line);
}

/// Write one line to DSH.
pub(crate) fn say(line: &Value) {
    let mut out = std::io::stdout().lock();
    // DSH is gone when this fails; its closed input ends the loop.
    _ = writeln!(out, "{line}").and_then(|()| out.flush());
}

async fn handle(driver: &Arc<CuaDriver>, request: Value) -> Result<Value, String> {
    match request["method"].as_str() {
        Some("tools") => {
            let tools = driver.list_tools_json().await.map_err(|error| error.to_string())?;
            serde_json::from_str(&tools).map_err(|error| error.to_string())
        }
        Some("application") => {
            tokio::task::spawn_blocking(move || applications::find(&applications::Selector::new(&request)))
                .await
                .map_err(|error| error.to_string())?
        }
        Some("closeup") => {
            tokio::task::spawn_blocking(move || closeup(&request)).await.map_err(|error| error.to_string())?
        }
        Some("displays") => {
            tokio::task::spawn_blocking(move || displays(&request)).await.map_err(|error| error.to_string())?
        }
        Some("close_control_center") => tokio::task::spawn_blocking(platform_macos::control_center::close)
            .await
            .map_err(|error| error.to_string())?
            .map(|()| json!({}))
            .map_err(|error| error.to_string()),
        Some(method @ ("call" | "live")) => {
            let tool = request["tool"].as_str().ok_or("a call names its tool")?;
            // Older helpers must refuse Live View input rather than interpreting
            // normalized coordinates as screenshot pixels. The model cannot
            // enter this path through an ordinary driver call.
            let args = &request["arguments"];
            if method == "live" {
                if !matches!(tool, "click" | "scroll" | "drag" | "type_text" | "press_key")
                    || args["session"] != "dsh-live" || args["delivery_mode"] != "background"
                    || !args["window_id"].is_u64() || !args["pid"].is_u64()
                    || (matches!(tool, "click" | "scroll" | "drag") && !args["dsh_live_frame"].is_array())
                    || args.get("dsh_live_press").is_some_and(|press| tool != "click" || !press.is_boolean())
                {
                    return Err("invalid Live View event".into());
                }
            } else if args.get("dsh_live_frame").is_some()
                || args.get("dsh_live_press").is_some()
                || args["session"] == "dsh-live"
            {
                return Err("reserved for Live View".into());
            }
            let key = args["session"].as_str().unwrap_or_default().to_owned();
            let mut aimed = platform_macos::cursor::overlay::last_target(&key).map(|(seq, ..)| seq);
            // The window to report aims in. The arguments of a call that names
            // an element can leave it out.
            let viewed = request["pointer"]
                .as_u64()
                .and_then(|id| u32::try_from(id).ok())
                .filter(|_| method == "call");
            // The user's app is watched across the whole batch, not step by step.
            let _front = match batch_target(tool, args).filter(|_| method == "call") {
                Some(pid) => tokio::task::spawn_blocking(move || platform_macos::key_focus_guard::hold(pid))
                    .await
                    .ok()
                    .flatten(),
                None => None,
            };
            let step = batch_progress::Running::default();
            let work = batch_progress::scope(
                step.clone(),
                stage_times::scope(driver.call_tool(tool.to_owned(), request["arguments"].to_string())),
            );
            tokio::pin!(work);
            let (result, stages) = loop {
                tokio::select! {
                    biased;
                    done = &mut work => break done,
                    () = tokio::time::sleep(AIM_EVERY), if viewed.is_some() => {
                        let action = action_name(step.tool().unwrap_or(tool));
                        if let Some(pointer) = viewed.and_then(|window| aim(&key, window, &mut aimed, action)) {
                            say(&json!({ "session": key, "pointer": pointer }));
                        }
                    }
                }
            };
            let result = result.map_err(|error| error.to_string())?;
            let mut answer: Value = serde_json::from_str(&result.raw_json).map_err(|error| error.to_string())?;
            // DSH's local timings; never shown to the model.
            if !stages.is_empty() {
                answer["dsh_stages"] = stages.iter().map(|(name, took)| json!([name, took.as_micros() as u64])).collect();
            }
            let action = action_name(step.tool().unwrap_or(tool));
            if let Some(pointer) = viewed.and_then(|window| aim(&key, window, &mut aimed, action)) {
                answer["dsh_pointer"] = pointer;
            }
            Ok(answer)
        }
        _ => Err("unknown method".into()),
    }
}

/// A part of a window of `pid` at the screen's own size, as PNG. `area` is its
/// left, top, width and height as fractions of the window.
fn closeup(request: &Value) -> Result<Value, String> {
    let unknown = || "this window is not one of the application's".to_owned();
    let window = request["window_id"].as_u64().and_then(|id| u32::try_from(id).ok()).ok_or_else(unknown)?;
    let owner = platform_macos::windows::window_info_by_id(window).ok_or_else(unknown)?;
    if request["pid"].as_i64() != Some(i64::from(owner.pid)) {
        return Err(unknown());
    }
    let area: Vec<f64> = request["area"].as_array().into_iter().flatten().filter_map(Value::as_f64).collect();
    let area = <[f64; 4]>::try_from(area).map_err(|_| "a close-up names its area")?;
    let picture = platform_macos::capture::screenshot_window_image(window).map_err(|error| format!("{error:#}"))?;
    let (data, width, height) = cropped(picture, area)?;
    Ok(json!({ "data": base64::engine::general_purpose::STANDARD.encode(data), "width": width, "height": height }))
}

/// The long side of a picture of a display, in pixels. Text stays legible.
const SCREEN_LONGEST: u32 = 2000;

/// A picture of every display, without the windows of the processes in
/// `without`: applications the person refused, and DSH itself.
fn displays(request: &Value) -> Result<Value, String> {
    let without: Option<Vec<i32>> = request["without"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|pid| pid.as_i64().and_then(|pid| i32::try_from(pid).ok()))
        .collect();
    let without = without.ok_or("a process to leave out is not a process ID")?;
    let pictures = platform_macos::capture::screenshot_displays(without, SCREEN_LONGEST)
        .map_err(|error| format!("{error:#}"))?;
    let displays: Vec<Value> = pictures
        .into_iter()
        .map(|display| {
            json!({
                "data": base64::engine::general_purpose::STANDARD.encode(display.png),
                "width": display.size.0, "height": display.size.1,
                "bounds": display.bounds, "main": display.main,
            })
        })
        .collect();
    Ok(json!({ "displays": displays }))
}

/// The `area` of `picture`, as fractions of it, as PNG with its size.
fn cropped(picture: CapturedImage, area: [f64; 4]) -> Result<(Vec<u8>, u32, u32), String> {
    let picture = match picture {
        CapturedImage::Png(data) => image::load_from_memory(&data).map_err(|error| error.to_string())?.to_rgba8(),
        CapturedImage::Rgba(frame) => {
            image::RgbaImage::from_raw(frame.width, frame.height, frame.rgba).ok_or("the picture is incomplete")?
        }
    };
    let side = |start: f64, long: f64, most: u32| {
        let at = |share: f64| (share.clamp(0.0, 1.0) * f64::from(most)).round() as u32;
        let first = at(start).min(most.saturating_sub(1));
        (first, at(start + long).clamp(first + 1, most) - first)
    };
    let (left, width) = side(area[0], area[2], picture.width());
    let (top, height) = side(area[1], area[3], picture.height());
    let part = image::imageops::crop_imm(&picture, left, top, width, height).to_image();
    let part = image::DynamicImage::ImageRgba8(part).to_rgb8();
    let mut data = Vec::new();
    part.write_to(&mut std::io::Cursor::new(&mut data), image::ImageFormat::Png).map_err(|error| error.to_string())?;
    Ok((data, width, height))
}

/// How often a running call is asked where the agent aims now.
const AIM_EVERY: std::time::Duration = std::time::Duration::from_millis(50);

/// Where the cursor of `key` was sent in `window` since `aimed`, for Live View.
fn aim(key: &str, window: u32, aimed: &mut Option<u64>, action: Option<&str>) -> Option<Value> {
    let (seq, x, y) = platform_macos::cursor::overlay::last_target(key).filter(|(seq, ..)| *aimed != Some(*seq))?;
    *aimed = Some(seq);
    let mut pointer = pointer_in(window, x, y)?;
    if let Some(action) = action {
        pointer["action"] = json!(action);
    }
    Some(pointer)
}

/// What Live View calls the action of `tool`. Only its kind, never what was
/// typed or pressed.
fn action_name(tool: &str) -> Option<&'static str> {
    match tool {
        "click" | "double_click" | "right_click" => Some("click"),
        "drag" => Some("drag"),
        "scroll" => Some("scroll"),
        "type_text" | "set_value" => Some("type"),
        "press_key" | "hotkey" => Some("key"),
        _ => None,
    }
}

/// The application a `run_steps` batch works in.
fn batch_target(tool: &str, arguments: &Value) -> Option<i32> {
    if tool != "run_steps" {
        return None;
    }
    let steps = arguments["steps"].as_array().into_iter().flatten().map(|step| &step["args"]["pid"]);
    std::iter::once(&arguments["pid"])
        .chain(steps)
        .find_map(Value::as_i64)
        .and_then(|pid| i32::try_from(pid).ok())
        .filter(|pid| *pid > 0)
}

#[cfg(test)]
#[path = "pointer_tests.rs"]
mod pointer_tests;

#[cfg(test)]
mod tests {
    #[test]
    fn a_stop_reaches_the_request_it_names_and_a_batch_may_finish_its_step() {
        use serde_json::json;
        let stop = super::stoppable(9001);
        super::end(9002, &json!({ "method": "stop", "now": true }));
        assert!(!stop.asked());
        super::end(9001, &json!({ "method": "stop" }));
        assert!(stop.asked() && !stop.asked_now());
        super::end(9001, &json!({ "method": "stop", "now": true }));
        assert!(stop.asked_now());
        // It still answers for itself, once.
        assert!(super::RUNNING.lock().unwrap().contains_key(&9001));
        super::finish(9001, Err("done".into()));
        assert!(!super::RUNNING.lock().unwrap().contains_key(&9001));
    }

    #[test]
    fn a_close_up_is_the_named_part_of_a_window_s_picture() {
        use cua_driver_core::image_utils::{CapturedImage, encode_rgba_to_png};
        let picture = image::RgbaImage::from_fn(200, 100, |x, y| image::Rgba([x as u8, y as u8, 7, 255]));
        let png = CapturedImage::Png(encode_rgba_to_png(picture.as_raw(), 200, 100).unwrap());
        let (data, width, height) = super::cropped(png, [0.25, 0.5, 0.5, 0.1]).unwrap();
        assert_eq!((width, height), (100, 10));
        let part = image::load_from_memory(&data).unwrap().to_rgb8();
        assert_eq!((part.get_pixel(0, 0).0, part.get_pixel(99, 9).0), ([50, 50, 7], [149, 59, 7]));
        // Never empty, and never past the window.
        let png = CapturedImage::Png(encode_rgba_to_png(picture.as_raw(), 200, 100).unwrap());
        let (_, width, height) = super::cropped(png, [0.999, 0.9, 0.5, 0.5]).unwrap();
        assert_eq!((width, height), (1, 10));
    }

    #[test]
    fn an_action_is_named_by_its_kind() {
        assert_eq!(super::action_name("hotkey"), Some("key"));
        assert_eq!(super::action_name("type_text"), Some("type"));
        assert_eq!(super::action_name("wait_for"), None);
        assert_eq!(super::action_name("run_steps"), None);
    }

    #[test]
    fn an_aim_is_told_once() {
        // A cursor nobody moved has none, and an old one is not told again.
        assert!(super::aim("no such chat", 1, &mut None, Some("key")).is_none());
        let mut aimed = Some(3);
        assert!(super::aim("no such chat", 1, &mut aimed, None).is_none());
        assert_eq!(aimed, Some(3));
    }

    #[test]
    fn only_a_batch_names_an_application_to_watch() {
        use serde_json::json;
        let target = super::batch_target;
        assert_eq!(target("run_steps", &json!({ "pid": 7, "steps": [] })), Some(7));
        assert_eq!(target("run_steps", &json!({ "steps": [{ "wait_for": {} }, { "args": { "pid": 9 } }] })), Some(9));
        assert_eq!(target("run_steps", &json!({ "steps": [] })), None);
        assert_eq!(target("click", &json!({ "pid": 7 })), None);
    }

    #[test]
    fn the_agent_pointer_is_a_fraction_of_its_window_or_nothing() {
        let window = (100.0, 50.0, 400.0, 200.0);
        assert_eq!(super::fraction(300.0, 150.0, window), Some((0.5, 0.5)));
        assert_eq!(super::fraction(99.0, 150.0, window), None);
        assert_eq!(super::fraction(500.0, 150.0, window), None);
        assert_eq!(super::fraction(300.0, 150.0, (0.0, 0.0, 0.0, 10.0)), None);
    }

    use cursor_overlay::{CursorOptions, OverlayCommand, ReducedMotion, RenderStateCore, render_frame};

    #[test]
    fn private_viewer_fields_pass_the_actual_closed_sdk_schemas() {
        // Inspect the SDK registry without starting the overlay, opening an
        // app, capturing pixels, or posting an input event.
        let catalog = platform_macos::register_tools().tools_list();
        let tools = catalog["tools"].as_array().unwrap();
        for name in ["click", "drag", "scroll", "press_key", "type_text"] {
            let tool = tools.iter().find(|tool| tool["name"] == name).unwrap();
            let schema = &tool["inputSchema"];
            assert_eq!(schema["additionalProperties"], false, "{name}");
            let props = &schema["properties"];
            for key in ["window_id", "pid", "delivery_mode", "session", "post_action_wait"] {
                assert!(props[key].is_object(), "{name} missing {key}");
            }
            if matches!(name, "click" | "drag" | "scroll") {
                assert_eq!(props["dsh_live_frame"]["type"], "array", "{name}");
            }
            if name == "click" {
                assert_eq!(props["dsh_live_press"]["type"], "boolean");
            }
        }
    }

    fn move_to(core: &mut RenderStateCore, x: f64) {
        core.apply_command_base(OverlayCommand::MoveTo {
            x, y: 30.0, end_heading_radians: cursor_overlay::trajectory::REST_HEADING, target: None,
        }, true, true);
    }

    fn assert_tip(core: &RenderStateCore, x: f64) {
        let tip = cursor_overlay::pointer_for_anchor(core.pos.0, core.pos.1, core.heading);
        assert!((tip.0 - x).hypot(tip.1 - 30.0) < 1e-8, "hotspot: {tip:?}");
    }

    #[test]
    fn short_and_long_overlay_moves_finish_in_eight_ms_without_a_waiter() {
        for distance in [24.0, 1800.0] {
            let mut core = RenderStateCore::new(super::cursor_config());
            assert!(core.cfg.enabled && core.cfg.low_latency);
            assert_eq!(core.options(), CursorOptions::NONE);
            assert_eq!(core.motion.resolved_effects(), cursor_overlay::ResolvedEffects::NONE);
            move_to(&mut core, 0.0);
            core.tick_motion(0.0);
            move_to(&mut core, distance);
            let planned = core.trajectory.as_ref().unwrap();
            assert_eq!(planned.duration(), 0.008);
            assert_eq!(planned.arrival_t, 0.008);
            assert!(!core.arrival_pending);
            assert!(!core.tick_motion(0.004));
            assert_tip(&core, distance * 0.5);
            assert!(!core.tick_motion(0.004));
            assert_tip(&core, distance);
            assert!(!core.is_moving());
        }
    }

    #[test]
    fn press_drag_and_release_follow_event_positions_not_an_older_glide() {
        let mut core = RenderStateCore::new(super::cursor_config());
        move_to(&mut core, -200.0);
        move_to(&mut core, 23.0);
        core.apply_command_base(OverlayCommand::SetPressed(true), true, true);
        assert_tip(&core, 23.0);
        for x in [27.0, 51.5, 90.0] {
            core.apply_command_base(cursor_overlay::track_pointer_command(x, 30.0), true, true);
            assert_tip(&core, x);
            assert!(!core.is_moving());
        }
        core.apply_command_base(OverlayCommand::SetPressed(false), true, true);
        core.tick_motion(0.016);
        assert_tip(&core, 90.0);
    }

    #[test]
    fn motion_blur_clears_after_one_frame_and_reduce_motion_snaps() {
        let frame = |core: &RenderStateCore| render_frame(core, 128, 96, 0.0, 0.0, None, 1.0);
        let mut core = RenderStateCore::new(super::cursor_config());
        move_to(&mut core, 0.0);
        core.tick_motion(0.0);
        move_to(&mut core, 80.0);
        core.tick_motion(0.016);
        let transit = frame(&core);
        core.tick_motion(0.016);
        let sharp = frame(&core);
        assert!(transit.data() != sharp.data());
        let sample = |start| {
            let mut moving = RenderStateCore::new(super::cursor_config());
            move_to(&mut moving, start);
            moving.tick_motion(0.0);
            move_to(&mut moving, 80.0);
            moving.tick_motion(0.008);
            frame(&moving)
        };
        assert!(sample(79.5).data() == sharp.data()); // Small correction.
        assert!(sample(48.0).data() != sample(60.0).data()); // Speed-dependent.
        assert!(sample(-1800.0).data() == sample(-100.0).data()); // Capped.
        let mut cfg = super::cursor_config();
        cfg.reduced_motion = ReducedMotion::On;
        let mut reduced = RenderStateCore::new(cfg);
        move_to(&mut reduced, 0.0);
        reduced.tick_motion(0.0);
        move_to(&mut reduced, 80.0);
        assert_tip(&reduced, 80.0);
        assert!(!reduced.is_moving());
        reduced.tick_motion(0.008);
        assert_eq!(frame(&reduced).data(), sharp.data());
    }
}
