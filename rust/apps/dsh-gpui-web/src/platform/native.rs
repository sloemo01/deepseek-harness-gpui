//! Native (macOS) implementations of the platform API.

#[cfg(target_os = "macos")]
use std::cell::Cell;
use std::cell::RefCell;
use std::sync::OnceLock;
use std::time::Instant;

#[cfg(target_os = "macos")]
use objc::{
    class, msg_send,
    runtime::{BOOL, Object, YES},
    sel, sel_impl,
};

/// Renderer counters reported by diagnostics. The native renderer reports none,
/// so every value stays zero natively.
#[derive(Default, Clone, Copy)]
pub(crate) struct RendererStats {
    pub frames: u64,
    pub draw_calls: u32,
    pub uploaded_bytes: usize,
    pub gpu_buffer_bytes: usize,
    pub gpu_atlas_texture_bytes: usize,
    pub gpu_path_target_bytes: usize,
    pub gpu_backdrop_target_bytes: usize,
    pub scratch_capacity_bytes: usize,
    pub atlas_textures: [usize; 2],
    pub atlas_tiles: usize,
    pub atlas_evicted_tiles: usize,
}

pub(crate) fn renderer_stats() -> RendererStats {
    RendererStats::default()
}

/// The system's "Reduce motion" setting, read again at most once a second:
/// views ask for it in every frame.
#[cfg(target_os = "macos")]
pub(crate) fn reduced_motion() -> bool {
    thread_local! {
        static KNOWN: Cell<Option<(Instant, bool)>> = const { Cell::new(None) };
    }
    if let Some((read, reduced)) = KNOWN.get()
        && read.elapsed().as_secs() < 1
    {
        return reduced;
    }
    // SAFETY: the shared workspace lives as long as the process, and the
    // property takes no arguments and returns a BOOL.
    let reduced = unsafe {
        let workspace: *mut Object = msg_send![class!(NSWorkspace), sharedWorkspace];
        let reduced: BOOL = msg_send![workspace, accessibilityDisplayShouldReduceMotion];
        reduced == YES
    };
    KNOWN.set(Some((Instant::now(), reduced)));
    reduced
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn reduced_motion() -> bool {
    false
}

/// TODO(native): read NSWorkspace accessibilityDisplayShouldIncreaseContrast.
pub(crate) fn forced_colors() -> bool {
    false
}

pub(crate) fn now_ms() -> Option<f64> {
    static START: OnceLock<Instant> = OnceLock::new();
    Some(START.get_or_init(Instant::now).elapsed().as_secs_f64() * 1000.0)
}

pub(crate) fn memory_bytes() -> usize {
    0
}

thread_local! {
    static APP: RefCell<Option<gpui::AsyncApp>> = const { RefCell::new(None) };
}

/// Borrow the app handle; `false` once thread-local teardown has begun (a
/// destructor running at exit must not panic, which aborts the process).
fn with_app_handle(f: impl FnOnce(&Option<gpui::AsyncApp>) -> bool) -> bool {
    APP.try_with(|app| match app.try_borrow() {
        Ok(app) => f(&app),
        Err(_) => false,
    })
    .unwrap_or(false)
}

gpui::actions!(
    dsh_native_app,
    [EditUndo, EditRedo, EditCut, EditCopy, EditPaste, EditSelectAll]
);

gpui::actions!(
    dsh_native_app,
    [QuitApp, HideApp, HideOtherApps, ShowAllApps, MinimizeWindow, UseNativeInterface, UseOriginalInterface]
);

/// Give platform services access to the app. Call once on the main thread.
pub(crate) fn install(cx: &mut gpui::App) {
    APP.with_borrow_mut(|slot| *slot = Some(cx.to_async()));
    preload_time_zone_inventory();
    install_app_menu(cx);
    let _ = previous_quit_at();
    cx.on_app_quit(|_| {
        record_quit_at();
        flush_storage();
        // Release the app handle while thread locals are still alive, so
        // nothing reaches APP from a destructor during thread teardown.
        let _ = APP.try_with(|slot| slot.borrow_mut().take());
        // gpui polls quit futures only after every quit handler has run and
        // the windows are gone. Leave the process here: AppKit's `exit()`
        // runs thread-local destructors whose drops reach thread locals that
        // are already destroyed, which aborts the app on every quit.
        async {
            log::logger().flush();
            unsafe extern "C" {
                fn _exit(status: i32) -> !;
            }
            // SAFETY: `_exit` takes no pointers and never returns; all quit
            // work has completed before this future is polled.
            unsafe { _exit(0) }
        }
    })
    .detach();
}

thread_local! {
    static MAIN_WINDOW: Cell<Option<gpui::AnyWindowHandle>> = const { Cell::new(None) };
}

#[cfg(target_os = "macos")]
const LEFT_FULL_SCREEN: &str = "NSWindowDidExitFullScreenNotification";

/// The close button puts the main window away and leaves everything in it
/// running, as the original does. [`show_main_window`] brings it back.
pub(crate) fn keep_main_window(window: &mut gpui::Window, cx: &mut gpui::App) {
    MAIN_WINDOW.set(Some(window.window_handle()));
    #[cfg(target_os = "macos")]
    window.on_window_should_close(cx, |window, cx| {
        let Some(window) = ns_window(window) else { return true };
        // Outside this update: AppKit tells the window what happens to it.
        cx.spawn(async move |_| put_away(window)).detach();
        false
    });
    #[cfg(not(target_os = "macos"))]
    let _ = cx;
}

/// For the Dock icon, which macOS reports when no window is to be seen.
pub(crate) fn show_main_window(cx: &mut gpui::App) {
    let Some(main) = MAIN_WINDOW.get() else {
        cx.activate(true);
        return;
    };
    let _ = main.update(cx, |_, window, cx| {
        #[cfg(target_os = "macos")]
        if let Some(window) = ns_window(window) {
            cx.spawn(async move |_| bring_back(window)).detach();
        }
        window.activate_window();
        cx.activate(true);
    });
}

#[cfg(target_os = "macos")]
fn ns_window(window: &gpui::Window) -> Option<*mut Object> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let handle = HasWindowHandle::window_handle(window).ok()?;
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else { return None };
    let view = handle.ns_view.as_ptr().cast::<Object>();
    // SAFETY: gpui's view lives as long as the window it is asked for.
    let window: *mut Object = unsafe { msg_send![view, window] };
    (!window.is_null()).then_some(window)
}

/// Where a window that is to be closed goes.
#[cfg(any(target_os = "macos", test))]
#[derive(Debug, PartialEq, Eq)]
enum Closing {
    /// It stays: a question over it waits for an answer.
    Stay,
    /// Hidden in full screen, it would leave an empty black space.
    LeaveFullScreen,
    Hide,
}

#[cfg(any(target_os = "macos", test))]
fn closing(asks: bool, full_screen: bool) -> Closing {
    match (asks, full_screen) {
        (true, _) => Closing::Stay,
        (false, true) => Closing::LeaveFullScreen,
        (false, false) => Closing::Hide,
    }
}

#[cfg(target_os = "macos")]
fn notifications() -> *mut Object {
    // SAFETY: the shared center lives as long as the process.
    unsafe { msg_send![class!(NSNotificationCenter), defaultCenter] }
}

/// Hides a window when it has left full screen, once: something other than the
/// Dock icon may bring the window back, and leaving full screen again is then
/// no wish to close it.
#[cfg(target_os = "macos")]
fn hides_once() -> *mut Object {
    extern "C" fn left(this: &Object, _: objc::runtime::Sel, note: *mut Object) {
        // SAFETY: AppKit hands over the notification of a live window.
        unsafe {
            let nothing: *mut Object = std::ptr::null_mut();
            let window: *mut Object = msg_send![note, object];
            let _: () = msg_send![notifications(), removeObserver: this name: ns_string(LEFT_FULL_SCREEN) object: window];
            let _: () = msg_send![window, orderOut: nothing];
        }
    }
    static OBSERVER: OnceLock<usize> = OnceLock::new();
    *OBSERVER.get_or_init(|| {
        let mut decl = objc::declare::ClassDecl::new("DSHHidesOnce", class!(NSObject)).expect("a new class");
        // SAFETY: the method has the shape of a notification's; the one object
        // of this class is never released.
        unsafe {
            decl.add_method(sel!(leftFullScreen:), left as extern "C" fn(&Object, objc::runtime::Sel, *mut Object));
            let observer: *mut Object = msg_send![decl.register(), new];
            observer as usize
        }
    }) as *mut Object
}

#[cfg(target_os = "macos")]
fn put_away(window: *mut Object) {
    // SAFETY: the main window lives as long as the application; its close button
    // no longer closes it.
    unsafe {
        let nothing: *mut Object = std::ptr::null_mut();
        let sheet: *mut Object = msg_send![window, attachedSheet];
        let style: usize = msg_send![window, styleMask];
        // NSWindowStyleMaskFullScreen
        match closing(!sheet.is_null(), style & (1 << 14) != 0) {
            Closing::Stay => {}
            Closing::LeaveFullScreen => {
                let _: () = msg_send![notifications(), addObserver: hides_once() selector: sel!(leftFullScreen:) name: ns_string(LEFT_FULL_SCREEN) object: window];
                let _: () = msg_send![window, toggleFullScreen: nothing];
            }
            Closing::Hide => {
                let _: () = msg_send![window, orderOut: nothing];
            }
        }
    }
}

#[cfg(target_os = "macos")]
fn bring_back(window: *mut Object) {
    // SAFETY: as in `put_away`.
    unsafe {
        let nothing: *mut Object = std::ptr::null_mut();
        let _: () = msg_send![notifications(), removeObserver: hides_once() name: ns_string(LEFT_FULL_SCREEN) object: window];
        let small: BOOL = msg_send![window, isMiniaturized];
        if small == YES {
            let _: () = msg_send![window, deminiaturize: nothing];
        }
    }
}

#[cfg(target_os = "macos")]
fn ns_string(text: &str) -> *mut Object {
    let text = std::ffi::CString::new(text).unwrap_or_default();
    // SAFETY: `text` ends with a zero byte and is copied.
    unsafe { msg_send![class!(NSString), stringWithUTF8String: text.as_ptr()] }
}

/// The macOS application menu and its standard shortcuts. Oracle:
/// `apps/desktop/src/main.ts` builds the app menu with hide commands and
/// `role: 'quit'`. Without a menu, Cmd-Q does nothing and the only way out
/// is the Dock.
fn install_app_menu(cx: &mut gpui::App) {
    use gpui::{KeyBinding, Menu, MenuItem, OsAction};
    cx.on_action(|_: &QuitApp, cx| crate::app::quit_asked(MAIN_WINDOW.get(), cx));
    cx.on_action(|_: &UseNativeInterface, cx| super::plugin_bridge::use_native_interface(cx));
    cx.on_action(|_: &UseOriginalInterface, cx| super::plugin_bridge::use_original_interface(cx));
    cx.on_action(|_: &HideApp, cx| cx.hide());
    cx.on_action(|_: &HideOtherApps, cx| cx.hide_other_apps());
    cx.on_action(|_: &ShowAllApps, cx| cx.unhide_other_apps());
    cx.on_action(|_: &MinimizeWindow, cx| {
        if let Some(window) = cx.active_window() {
            let _ = window.update(cx, |_, window, _| window.minimize_window());
        }
    });
    cx.on_action(|_: &EditUndo, cx| edit("cmd-z", Some("undo:"), cx));
    cx.on_action(|_: &EditRedo, cx| edit("cmd-shift-z", Some("redo:"), cx));
    cx.on_action(|_: &EditCut, cx| edit("cmd-x", None, cx));
    cx.on_action(|_: &EditCopy, cx| edit("cmd-c", None, cx));
    cx.on_action(|_: &EditPaste, cx| edit("cmd-v", None, cx));
    cx.on_action(|_: &EditSelectAll, cx| edit("cmd-a", None, cx));
    cx.bind_keys([
        // For the menu alone: nothing has this context, so no field of the
        // native window finds its own keys taken.
        KeyBinding::new("cmd-z", EditUndo, Some(MENU_ONLY)),
        KeyBinding::new("cmd-shift-z", EditRedo, Some(MENU_ONLY)),
        KeyBinding::new("cmd-x", EditCut, Some(MENU_ONLY)),
        KeyBinding::new("cmd-c", EditCopy, Some(MENU_ONLY)),
        KeyBinding::new("cmd-v", EditPaste, Some(MENU_ONLY)),
        KeyBinding::new("cmd-a", EditSelectAll, Some(MENU_ONLY)),
        KeyBinding::new("cmd-q", QuitApp, None),
        KeyBinding::new("cmd-h", HideApp, None),
        KeyBinding::new("alt-cmd-h", HideOtherApps, None),
        KeyBinding::new("cmd-m", MinimizeWindow, None),
    ]);
    cx.set_menus(vec![
        Menu {
            name: "DeepSeek Harness GPUI".into(),
            items: vec![
                MenuItem::action("Hide DeepSeek Harness GPUI", HideApp),
                MenuItem::action("Hide Others", HideOtherApps),
                MenuItem::action("Show All", ShowAllApps),
                MenuItem::separator(),
                MenuItem::action("Quit DeepSeek Harness GPUI", QuitApp),
            ],
        },
        // AppKit sends these to whatever has the keyboard. Web pages and the
        // system's panels answer by themselves; `edit` does the rest.
        Menu {
            name: "Edit".into(),
            items: vec![
                MenuItem::os_action("Undo", EditUndo, OsAction::Undo),
                MenuItem::os_action("Redo", EditRedo, OsAction::Redo),
                MenuItem::separator(),
                MenuItem::os_action("Cut", EditCut, OsAction::Cut),
                MenuItem::os_action("Copy", EditCopy, OsAction::Copy),
                MenuItem::os_action("Paste", EditPaste, OsAction::Paste),
                MenuItem::os_action("Select All", EditSelectAll, OsAction::SelectAll),
            ],
        },
        Menu {
            name: "View".into(),
            items: vec![
                MenuItem::action("Use Native Interface", UseNativeInterface),
                MenuItem::action("Use Original Interface", UseOriginalInterface),
            ],
        },
        Menu {
            name: "Window".into(),
            items: vec![MenuItem::action("Minimize", MinimizeWindow)],
        },
    ]);
}

const MENU_ONLY: &str = "OnlyInTheEditMenu";

/// Who an entry of the Edit menu is for.
#[derive(Debug, PartialEq, Eq)]
enum EditTarget {
    /// The window's own field, which knows it as a key press.
    Field,
    /// The page or panel with the keyboard.
    Responder,
    /// No one: the window had the key press and left it.
    Done,
}

/// `native` tells whether the window's own view has the keyboard, `pressed`
/// whether the entry was reached by its shortcut.
fn edit_target(native: bool, pressed: bool) -> EditTarget {
    match (native, pressed) {
        (false, _) => EditTarget::Responder,
        (true, false) => EditTarget::Field,
        (true, true) => EditTarget::Done,
    }
}

/// An entry of the Edit menu that nothing with the keyboard answered. gpui sends
/// undo and redo here at once, so they go on to `selector`.
#[cfg(target_os = "macos")]
fn edit(key: &'static str, selector: Option<&'static str>, cx: &mut gpui::App) {
    let (native, pressed) = unsafe {
        let app: *mut Object = msg_send![class!(NSApplication), sharedApplication];
        let window: *mut Object = msg_send![app, keyWindow];
        let focused: *mut Object =
            if window.is_null() { std::ptr::null_mut() } else { msg_send![window, firstResponder] };
        let native = focused.is_null()
            || objc::runtime::Class::get("GPUIView").is_none_or(|view| {
                let native: BOOL = msg_send![focused, isKindOfClass: view];
                native == YES
            });
        let event: *mut Object = msg_send![app, currentEvent];
        let kind: usize = if event.is_null() { 0 } else { msg_send![event, type] };
        // NSEventTypeKeyDown with Command: Return in the open menu is no shortcut.
        let pressed = kind == 10 && {
            let held: usize = msg_send![event, modifierFlags];
            held & (1 << 20) != 0
        };
        (native, pressed)
    };
    match edit_target(native, pressed) {
        EditTarget::Field => {
            // The menu reaches this inside an update of the window.
            cx.defer(move |cx| {
                if let (Some(window), Ok(key)) = (cx.active_window(), gpui::Keystroke::parse(key)) {
                    let _ = window.update(cx, |_, window, cx| window.dispatch_keystroke(key, cx));
                }
            });
        }
        EditTarget::Responder => {
            let Some(selector) = selector else { return };
            // Outside this update: what answers may call back into the app.
            cx.spawn(async move |_| unsafe {
                let app: *mut Object = msg_send![class!(NSApplication), sharedApplication];
                let nobody: *mut Object = std::ptr::null_mut();
                let _: BOOL =
                    msg_send![app, sendAction: objc::runtime::Sel::register(selector) to: nobody from: nobody];
            })
            .detach();
        }
        EditTarget::Done => {}
    }
}

#[cfg(not(target_os = "macos"))]
fn edit(_: &'static str, _: Option<&'static str>, _: &mut gpui::App) {}

/// Run `f` with the app on the next main-thread turn; `false` before startup
/// or after shutdown. Callers are often event handlers that already borrow
/// the app, so `f` never runs inside the call.
pub(crate) fn with_app(f: impl FnOnce(&mut gpui::App) + 'static) -> bool {
    with_app_handle(|app| {
        let Some(app) = app.clone() else {
            return false;
        };
        app.foreground_executor()
            .clone()
            .spawn(async move {
                let _ = app.update(f);
            })
            .detach();
        true
    })
}

#[cfg(target_os = "macos")]
pub(crate) fn copy_text(text: &str) -> bool {
    if cfg!(test) {
        return false;
    }
    const NS_UTF8_STRING_ENCODING: usize = 4;
    unsafe {
        let pasteboard: *mut Object = msg_send![class!(NSPasteboard), generalPasteboard];
        let string: *mut Object = msg_send![class!(NSString), alloc];
        let string: *mut Object = msg_send![string,
            initWithBytes: text.as_ptr() length: text.len() encoding: NS_UTF8_STRING_ENCODING];
        if string.is_null() {
            return false;
        }
        let _: isize = msg_send![pasteboard, clearContents];
        let wrote: BOOL = msg_send![pasteboard, setString: string forType: ns_string("public.utf8-plain-text")];
        let _: () = msg_send![string, release];
        wrote == YES
    }
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn copy_text(text: &str) -> bool {
    let item = gpui::ClipboardItem::new_string(text.to_owned());
    with_app(|cx| cx.write_to_clipboard(item))
}

/// A debug build shows the layout for a finger with `DSH_FINGER` set.
pub(crate) fn touch_device() -> bool {
    cfg!(debug_assertions) && std::env::var_os("DSH_FINGER").is_some()
}

pub(crate) fn date_now() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |elapsed| elapsed.as_secs_f64() * 1000.0)
}

pub(crate) fn local_today() -> jiff::civil::Date {
    jiff::ZonedDateTime::now().date()
}

pub(crate) fn local_datetime(iso: &str) -> Option<jiff::civil::DateTime> {
    let at: jiff::Timestamp = iso.parse().ok()?;
    Some(at.to_zoned_datetime(jiff::tz::TimeZone::system()).datetime())
}

pub(crate) fn utc_offset_seconds() -> i64 {
    i64::from(jiff::tz::TimeZone::system().to_offset(jiff::Timestamp::now()).seconds())
}

/// The system zone as a browser's `Intl.DateTimeFormat` names it. The Host
/// accepts only that ICU canonical name, and ICU keeps older names for some
/// zones the tz database renamed or linked (`Asia/Kolkata` is
/// `Asia/Calcutta`).
pub(crate) fn system_zone_name() -> String {
    let name = jiff::tz::TimeZone::system()
        .iana_name()
        .map_or_else(|| "UTC".to_owned(), str::to_owned);
    ICU_ZONE_NAMES
        .binary_search_by_key(&name.as_str(), |(tz, _)| tz)
        .map_or(name, |index| ICU_ZONE_NAMES[index].1.to_owned())
}

/// tz database names whose ICU canonical name differs, sorted by the first.
/// Generated by resolving every Area/Location zone of macOS's tz database
/// through Node's `Intl` (ICU of Node 26.5).
const ICU_ZONE_NAMES: &[(&str, &str)] = &[
    ("Africa/Asmara", "Africa/Asmera"),
    ("Africa/Timbuktu", "Africa/Bamako"),
    ("America/Argentina/Buenos_Aires", "America/Buenos_Aires"),
    ("America/Argentina/Catamarca", "America/Catamarca"),
    ("America/Argentina/ComodRivadavia", "America/Catamarca"),
    ("America/Argentina/Cordoba", "America/Cordoba"),
    ("America/Argentina/Jujuy", "America/Jujuy"),
    ("America/Argentina/Mendoza", "America/Mendoza"),
    ("America/Atikokan", "America/Coral_Harbour"),
    ("America/Atka", "America/Adak"),
    ("America/Ensenada", "America/Tijuana"),
    ("America/Fort_Wayne", "America/Indianapolis"),
    ("America/Indiana/Indianapolis", "America/Indianapolis"),
    ("America/Kentucky/Louisville", "America/Louisville"),
    ("America/Knox_IN", "America/Indiana/Knox"),
    ("America/Montreal", "America/Toronto"),
    ("America/Nipigon", "America/Toronto"),
    ("America/Nuuk", "America/Godthab"),
    ("America/Pangnirtung", "America/Iqaluit"),
    ("America/Porto_Acre", "America/Rio_Branco"),
    ("America/Rainy_River", "America/Winnipeg"),
    ("America/Rosario", "America/Cordoba"),
    ("America/Santa_Isabel", "America/Tijuana"),
    ("America/Shiprock", "America/Denver"),
    ("America/Thunder_Bay", "America/Toronto"),
    ("America/Virgin", "America/St_Thomas"),
    ("America/Yellowknife", "America/Edmonton"),
    ("Antarctica/South_Pole", "Antarctica/McMurdo"),
    ("Asia/Ashkhabad", "Asia/Ashgabat"),
    ("Asia/Choibalsan", "Asia/Ulaanbaatar"),
    ("Asia/Chongqing", "Asia/Shanghai"),
    ("Asia/Chungking", "Asia/Shanghai"),
    ("Asia/Dacca", "Asia/Dhaka"),
    ("Asia/Harbin", "Asia/Shanghai"),
    ("Asia/Ho_Chi_Minh", "Asia/Saigon"),
    ("Asia/Istanbul", "Europe/Istanbul"),
    ("Asia/Kashgar", "Asia/Urumqi"),
    ("Asia/Kathmandu", "Asia/Katmandu"),
    ("Asia/Kolkata", "Asia/Calcutta"),
    ("Asia/Macao", "Asia/Macau"),
    ("Asia/Tel_Aviv", "Asia/Jerusalem"),
    ("Asia/Thimbu", "Asia/Thimphu"),
    ("Asia/Ujung_Pandang", "Asia/Makassar"),
    ("Asia/Ulan_Bator", "Asia/Ulaanbaatar"),
    ("Asia/Yangon", "Asia/Rangoon"),
    ("Atlantic/Faroe", "Atlantic/Faeroe"),
    ("Atlantic/Jan_Mayen", "Arctic/Longyearbyen"),
    ("Australia/ACT", "Australia/Sydney"),
    ("Australia/Canberra", "Australia/Sydney"),
    ("Australia/Currie", "Australia/Hobart"),
    ("Australia/LHI", "Australia/Lord_Howe"),
    ("Australia/NSW", "Australia/Sydney"),
    ("Australia/North", "Australia/Darwin"),
    ("Australia/Queensland", "Australia/Brisbane"),
    ("Australia/South", "Australia/Adelaide"),
    ("Australia/Tasmania", "Australia/Hobart"),
    ("Australia/Victoria", "Australia/Melbourne"),
    ("Australia/West", "Australia/Perth"),
    ("Australia/Yancowinna", "Australia/Broken_Hill"),
    ("Europe/Belfast", "Europe/London"),
    ("Europe/Kyiv", "Europe/Kiev"),
    ("Europe/Nicosia", "Asia/Nicosia"),
    ("Europe/Tiraspol", "Europe/Chisinau"),
    ("Europe/Uzhgorod", "Europe/Kiev"),
    ("Europe/Zaporozhye", "Europe/Kiev"),
    ("Pacific/Chuuk", "Pacific/Truk"),
    ("Pacific/Johnston", "Pacific/Honolulu"),
    ("Pacific/Kanton", "Pacific/Enderbury"),
    ("Pacific/Pohnpei", "Pacific/Ponape"),
    ("Pacific/Samoa", "Pacific/Pago_Pago"),
    ("Pacific/Yap", "Pacific/Truk"),
    ("US/Pacific", "America/Los_Angeles"),
];

/// Matches `Intl.NumberFormat` unit style "long" for the shipped locales.
pub(crate) fn unit_text(value: u64, unit: &str, locale: &str) -> String {
    if locale.starts_with("zh") {
        let word = match unit {
            "hour" => "小时",
            "minute" => "分钟",
            _ => "秒",
        };
        return format!("{value}{word}");
    }
    let plural = if value == 1 { "" } else { "s" };
    format!("{value} {unit}{plural}")
}

/// `localStorage` for the native app: one JSON object per profile, persisted
/// off the UI thread after a short write coalescing delay.
pub(crate) struct Storage(());

#[derive(Debug)]
pub(crate) struct StorageError(String);

struct StorageFile {
    path: std::path::PathBuf,
    items: std::collections::BTreeMap<String, String>,
    dirty: bool,
}

static STORAGE: OnceLock<std::sync::Mutex<StorageFile>> = OnceLock::new();
static STORAGE_WRITE: std::sync::Mutex<()> = std::sync::Mutex::new(());
static STORAGE_FLUSH: OnceLock<std::sync::mpsc::Sender<()>> = OnceLock::new();

fn lock_storage() -> std::sync::MutexGuard<'static, StorageFile> {
    storage_file()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn storage_file() -> &'static std::sync::Mutex<StorageFile> {
    STORAGE.get_or_init(|| {
        let directory = std::env::var_os("DSH_DESKTOP_USER_DATA_DIR")
            .filter(|value| !value.is_empty())
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                let home = std::env::var_os("HOME").map_or_else(std::env::temp_dir, Into::into);
                std::path::PathBuf::from(home).join("Library/Application Support/dsh-native")
            });
        let path = directory.join("local-storage.json");
        let items = std::fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        std::sync::Mutex::new(StorageFile { path, items, dirty: false })
    })
}

fn write_storage(
    path: &std::path::Path,
    items: &std::collections::BTreeMap<String, String>,
) -> Result<(), StorageError> {
    let error = |error: std::io::Error| StorageError(error.to_string());
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(error)?;
    }
    let bytes = serde_json::to_vec(items).map_err(|e| StorageError(e.to_string()))?;
    let temporary = path.with_extension("json.tmp");
    std::fs::write(&temporary, bytes).map_err(error)?;
    std::fs::rename(&temporary, path).map_err(error)
}

/// Local-storage key of the epoch ms at which the app last quit normally.
const QUIT_AT_KEY: &str = "dsh.native.quitAt";

/// Epoch ms at which the previous run quit normally; `None` after a crash or
/// on first launch. Read once at install, before this run overwrites it.
pub(crate) fn previous_quit_at() -> Option<i64> {
    static PREVIOUS: std::sync::OnceLock<Option<i64>> = std::sync::OnceLock::new();
    *PREVIOUS.get_or_init(|| {
        lock_storage()
            .items
            .get(QUIT_AT_KEY)
            .and_then(|value| value.parse().ok())
    })
}

/// Stamp the quit time into local storage for the next run; the caller flushes.
fn record_quit_at() {
    let mut file = lock_storage();
    file.items
        .insert(QUIT_AT_KEY.to_owned(), (date_now() as i64).to_string());
    file.dirty = true;
}

fn flush_storage() {
    let _write = STORAGE_WRITE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let snapshot = {
        let mut file = lock_storage();
        if !file.dirty {
            return;
        }
        file.dirty = false;
        (file.path.clone(), file.items.clone())
    };
    if let Err(error) = write_storage(&snapshot.0, &snapshot.1) {
        lock_storage().dirty = true;
        log::warn!("native local storage flush failed: {}", error.0);
    }
}

fn flush_sender() -> &'static std::sync::mpsc::Sender<()> {
    STORAGE_FLUSH.get_or_init(|| {
        let (sender, receiver) = std::sync::mpsc::channel::<()>();
        let worker = std::thread::Builder::new()
            .name("dsh-local-storage-flush".to_owned())
            .spawn(move || {
                loop {
                    let Ok(()) = receiver.recv() else {
                        break;
                    };
                    std::thread::sleep(std::time::Duration::from_millis(100));
                    while receiver.try_recv().is_ok() {}
                    flush_storage();
                }
            });
        if let Err(error) = worker {
            log::warn!("native local storage flush worker failed to start: {error}");
        }
        sender
    })
}

fn schedule_storage_flush(file: &mut StorageFile) -> Result<(), StorageError> {
    file.dirty = true;
    flush_sender()
        .send(())
        .map_err(|_| StorageError("local storage flush worker is unavailable".to_owned()))
}

impl Storage {
    pub(crate) fn get_item(&self, key: &str) -> Result<Option<String>, StorageError> {
        Ok(lock_storage().items.get(key).cloned())
    }

    pub(crate) fn set_item(&self, key: &str, value: &str) -> Result<(), StorageError> {
        let mut file = lock_storage();
        if file.items.get(key).map(String::as_str) == Some(value) {
            return Ok(());
        }
        file.items.insert(key.to_owned(), value.to_owned());
        schedule_storage_flush(&mut file)
    }

    pub(crate) fn remove_item(&self, key: &str) -> Result<(), StorageError> {
        let mut file = lock_storage();
        if file.items.remove(key).is_some() {
            schedule_storage_flush(&mut file)?;
        }
        Ok(())
    }
}

#[cfg(not(test))]
pub(crate) fn local_storage() -> Option<Storage> {
    Some(Storage(()))
}

/// Unit tests never read or write the user's local storage.
#[cfg(test)]
pub(crate) fn local_storage() -> Option<Storage> {
    None
}


static TIME_ZONE_INVENTORY: OnceLock<Option<Vec<String>>> = OnceLock::new();

fn scan_time_zone_inventory() -> Option<Vec<String>> {
    fn walk(root: &std::path::Path, prefix: &str, zones: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(root) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') || matches!(name.as_str(), "posixrules" | "localtime") {
                continue;
            }
            let path = entry.path();
            let relative = if prefix.is_empty() { name.clone() } else { format!("{prefix}/{name}") };
            if path.is_dir() && !matches!(name.as_str(), "posix" | "right") {
                walk(&path, &relative, zones);
            } else if path.is_file() && relative.contains('/') {
                zones.push(relative);
            }
        }
    }
    let mut zones = Vec::new();
    walk(std::path::Path::new("/usr/share/zoneinfo"), "", &mut zones);
    zones.sort();
    (!zones.is_empty()).then_some(zones)
}

fn preload_time_zone_inventory() {
    static PRELOAD: std::sync::Once = std::sync::Once::new();
    PRELOAD.call_once(|| {
        let worker = std::thread::Builder::new()
            .name("dsh-time-zone-inventory".to_owned())
            .spawn(|| {
                let _ = TIME_ZONE_INVENTORY.set(scan_time_zone_inventory());
            });
        if let Err(error) = worker {
            log::warn!("time-zone inventory scanner failed to start: {error}");
        }
    });
}

/// IANA zone names installed with the operating system's time-zone database,
/// scanned once off the UI thread. Until that scan finishes the caller uses its
/// ordinary fallback catalog.
pub(crate) fn time_zone_inventory() -> Option<Vec<String>> {
    preload_time_zone_inventory();
    TIME_ZONE_INVENTORY.get().and_then(|zones| zones.clone())
}

/// Native CLDR generic zone names are not yet available; use the IANA name,
/// which stays stable and recognizable in the editor.
pub(crate) fn time_zone_name(zone: &str, _locale: &str, _at: i64) -> Option<String> {
    jiff::tz::TimeZone::get(zone).ok().map(|_| zone.to_owned())
}




/// Native sign-in opens the authorization page only once its URL exists.
pub(crate) struct BrowserPopup;

/// There is no blank native tab to preopen; the handle is a placeholder that
/// opens the real authorization URL on first navigation.
pub(crate) fn preopen_popup() -> Option<BrowserPopup> {
    Some(BrowserPopup)
}

impl BrowserPopup {
    pub(crate) fn close(&self) {}

    pub(crate) fn closed(&self) -> bool {
        false
    }

    pub(crate) fn navigate(&self, url: &str) {
        open_url(url);
    }
}

/// Open the feedback questionnaire. Native hidden-field parity still needs a
/// platform URL type; opening the oracle's base form preserves the gesture.
pub(crate) fn open_contact_form(base_url: &str, _version: &str) {
    open_url(base_url);
}

/// Write one log line to stderr.
pub(crate) fn console_log(level: log::Level, message: &str) {
    eprintln!("[{level}] {message}");
}

/// Native smoke tests do not expose a browser diagnostics object.
pub(crate) fn install_diagnostics_hook(
    _window_handle: gpui::AsyncWindowContext,
    _report: fn() -> String,
    _text_page: fn(u32),
    _turn_rail: fn() -> String,
) {
}

/// Native smoke tests do not expose a browser diagnostics object.
pub(crate) fn install_pages_hook(_report: fn() -> String) {}

/// Epoch `seconds` as a local date. Native locale date names are not yet
/// available, so use the user's local calendar in English month names.
pub(crate) fn format_date(seconds: u64, style: &str, locale: &str) -> String {
    let _ = locale;
    let Ok(at) = jiff::Timestamp::from_second(seconds as i64) else {
        return String::new();
    };
    let local = at.to_zoned_datetime(jiff::tz::TimeZone::system());
    let pattern = if style == "long" { "%B %-d, %Y" } else { "%b %-d, %Y" };
    local.strftime(pattern).to_string()
}

/// Locale-aware ordering is not yet available natively; byte ordering keeps
/// lists stable until ICU collation is wired into the platform layer.
pub(crate) fn compare_strings(a: &str, b: &str, locale: &str) -> std::cmp::Ordering {
    let _ = locale;
    a.cmp(b)
}

/// Whether the UI lays out for the macOS window frame (traffic lights over
/// the top-left corner; the system hides them in full screen).
/// Whether `DSH_DUMP_LINES=1` asks gpui to log every shaped line to stderr,
/// for comparing native text with the browser's.
pub(crate) fn dump_shaped_lines() -> bool {
    std::env::var_os("DSH_DUMP_LINES").is_some_and(|value| value == "1")
}

pub(crate) fn darwin_frame() -> bool {
    cfg!(target_os = "macos")
}

pub(crate) fn os_platform() -> String {
    if cfg!(target_os = "macos") {
        "MacIntel"
    } else if cfg!(target_os = "windows") {
        "Win32"
    } else {
        "Linux x86_64"
    }
    .to_owned()
}

pub(crate) fn random() -> f64 {
    use std::hash::{BuildHasher, Hasher};
    let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
    hasher.write_u128(Instant::now().elapsed().as_nanos());
    (hasher.finish() >> 11) as f64 / (1u64 << 53) as f64
}


/// The connected Host's mounted base URL.
pub(crate) fn page_base_url() -> Option<gpui::http_client::Url> {
    gpui::http_client::Url::parse(crate::transport::host_origin()?)
        .ok()?
        .join("/")
        .ok()
}


/// Origin of the connected Host.
pub(crate) fn page_origin() -> String {
    crate::transport::host_origin().unwrap_or_default().to_owned()
}

/// Run a local future on gpui's foreground event loop.
pub(crate) fn spawn_local(future: impl std::future::Future<Output = ()> + 'static) -> bool {
    with_app_handle(|app| {
        let Some(app) = app.clone() else {
            return false;
        };
        app.foreground_executor().clone().spawn(future).detach();
        true
    })
}

pub(crate) fn page_query() -> String {
    String::new()
}

#[cfg(test)]
thread_local! {
    /// Stands in for a browser page without encryption.
    pub(crate) static PRETEND_INSECURE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// No browser shows this window.
pub(crate) fn user_agent() -> String {
    String::new()
}

/// The app's window needs no encryption to use the microphone.
pub(crate) fn secure_page() -> bool {
    #[cfg(test)]
    return !PRETEND_INSECURE.get();
    #[cfg(not(test))]
    true
}

/// The app's window has no other page to go to.
pub(crate) fn go_to(_: &str) {}

pub(crate) fn reload() {}

pub(crate) fn take_fragment(_: &str) -> bool {
    false
}

pub(crate) fn home_screen() -> bool {
    false
}

pub(crate) async fn opens_socket(_: &str) -> bool {
    false
}

pub(crate) async fn frame_rate() -> Option<f64> {
    None
}

/// The app's window draws with Metal.
pub(crate) fn webgpu() -> Option<bool> {
    None
}

pub(crate) fn draw_with_webgpu(_: bool) {}

pub(crate) fn open_url(url: &str) {
    let url = url.to_owned();
    with_app(move |cx| cx.open_url(&url));
}

pub(crate) fn decode_uri_component(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let hex = std::str::from_utf8(bytes.get(index + 1..index + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            index += 3;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// `encodeURIComponent`: everything but `A-Z a-z 0-9 - _ . ! ~ * ' ( )` is
/// percent-encoded as UTF-8.
pub(crate) fn encode_uri_component(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// Show a finished download in Finder.
pub(crate) fn reveal_downloaded(path: &std::path::Path) {
    let path = path.to_owned();
    with_app(move |cx| cx.reveal_path(&path));
}

#[cfg(test)]
mod tests {
    #[cfg(target_os = "macos")]
    #[test]
    fn leaving_full_screen_hides_a_closed_window_once() {
        use super::{LEFT_FULL_SCREEN, hides_once, notifications, ns_string};
        use objc::{class, declare::ClassDecl, msg_send, runtime::{Object, Sel}, sel, sel_impl};
        use std::sync::atomic::{AtomicUsize, Ordering};
        static HIDDEN: AtomicUsize = AtomicUsize::new(0);
        extern "C" fn order_out(_: &Object, _: Sel, _: *mut Object) {
            HIDDEN.fetch_add(1, Ordering::Relaxed);
        }
        let mut decl = ClassDecl::new("DSHTestWindow", class!(NSObject)).unwrap();
        unsafe {
            decl.add_method(sel!(orderOut:), order_out as extern "C" fn(&Object, Sel, *mut Object));
            let window: *mut Object = msg_send![decl.register(), new];
            let _: () = msg_send![notifications(), addObserver: hides_once() selector: sel!(leftFullScreen:) name: ns_string(LEFT_FULL_SCREEN) object: window];
            for _ in 0..2 {
                let _: () = msg_send![notifications(), postNotificationName: ns_string(LEFT_FULL_SCREEN) object: window];
            }
            let _: () = msg_send![window, release];
        }
        assert_eq!(HIDDEN.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn the_close_button_puts_the_window_away() {
        use super::{Closing, closing};
        assert_eq!(closing(false, false), Closing::Hide);
        assert_eq!(closing(false, true), Closing::LeaveFullScreen);
        assert_eq!(closing(true, false), Closing::Stay, "a sheet is open");
        assert_eq!(closing(true, true), Closing::Stay);
    }

    #[test]
    fn a_shortcut_the_window_left_is_not_sent_to_it_again() {
        use super::{EditTarget, edit_target};
        assert_eq!(edit_target(true, true), EditTarget::Done);
        assert_eq!(edit_target(true, false), EditTarget::Field);
        assert_eq!(edit_target(false, true), EditTarget::Responder);
        assert_eq!(edit_target(false, false), EditTarget::Responder);
    }

    #[test]
    fn icu_zone_names_are_sorted_for_lookup() {
        assert!(super::ICU_ZONE_NAMES.windows(2).all(|pair| pair[0].0 < pair[1].0));
    }
}
