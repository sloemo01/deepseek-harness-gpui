#![allow(deprecated, unexpected_cfgs)]

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::{CStr, CString, c_char, c_void};
use std::sync::OnceLock;

use block::{Block, ConcreteBlock};
use cocoa::appkit::NSEventModifierFlags;
use cocoa::base::{BOOL, NO, YES, id, nil};
use cocoa::foundation::{NSPoint, NSRect, NSSize};
use dsh_ui_prelude::gpui::{App, Bounds, Global, Pixels, Window};
use objc::declare::ClassDecl;
use objc::rc::StrongPtr;
use objc::runtime::{Class, Object, Protocol, Sel};
use objc::{class, msg_send, sel, sel_impl};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use url::Url;

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGPathCreateMutable() -> *mut c_void;
    fn CGPathAddRect(path: *mut c_void, transform: *const c_void, rect: NSRect);
    fn CGPathAddRoundedRect(
        path: *mut c_void,
        transform: *const c_void,
        rect: NSRect,
        corner_width: f64,
        corner_height: f64,
    );
    fn CGPathRelease(path: *mut c_void);
}

use super::frame::{BrowserAddressState, BrowserFrameState, BrowserLoadError};

mod engine;
mod full_screen;
mod scheme;
mod shell;

pub use shell::{Dialog, DialogWords, PickReply, PickerWords, Request, SaveReply, Shell, choose_files, discard_dragged_files};

unsafe extern "C" {
    fn dlopen(filename: *const c_char, flag: i32) -> *mut c_void;
}

/// Load WebKit only when a plugin or browser surface first needs it. Keeping
/// the framework out of the executable's launch closure protects native input
/// startup on profiles with no browser-hosted UI.
fn ensure_framework() {
    static LOADED: OnceLock<bool> = OnceLock::new();
    let loaded = LOADED.get_or_init(|| unsafe {
        const RTLD_NOW: i32 = 2;
        const RTLD_GLOBAL: i32 = 8;
        let path = c"/System/Library/Frameworks/WebKit.framework/WebKit";
        !dlopen(path.as_ptr(), RTLD_NOW | RTLD_GLOBAL).is_null()
    });
    assert!(*loaded, "WebKit.framework cannot load");
}

thread_local! {
    /// Each web view's cut-outs, in its own coordinates, as its mask last drew
    /// them. A click there belongs to GPUI, which draws in the hole.
    static HOLES: std::cell::RefCell<HashMap<usize, Vec<NSRect>>> = std::cell::RefCell::default();
    static INPUT_REGIONS: std::cell::RefCell<HashMap<usize, Vec<NSRect>>> = std::cell::RefCell::default();
    static WHEEL_REGIONS: std::cell::RefCell<HashMap<usize, WheelRegions>> = std::cell::RefCell::default();
    /// Views owning a pressed pointer. Dragging must keep its capture after
    /// the pointer leaves the small DOM rectangle that accepted the press.
    static POINTER_CAPTURE: std::cell::RefCell<HashMap<usize, bool>> = std::cell::RefCell::default();
}

/// `WKWebView` whose cut-outs let the pointer through to the GPUI view below.
fn web_view_class() -> &'static Class {
    static CLASS: OnceLock<usize> = OnceLock::new();
    let class = *CLASS.get_or_init(|| {
        ensure_framework();
        let mut decl = ClassDecl::new("DSHBrowserWebView", class!(WKWebView)).unwrap();
        unsafe {
            decl.add_method(
                sel!(hitTest:),
                hit_test as extern "C" fn(&Object, Sel, NSPoint) -> id,
            );
            decl.add_method(
                sel!(mouseDown:),
                mouse_down as extern "C" fn(&Object, Sel, id),
            );
            decl.add_method(
                sel!(acceptsFirstResponder),
                accepts_first_responder as extern "C" fn(&Object, Sel) -> BOOL,
            );
            decl.add_method(
                sel!(dshLeavesKeyboard),
                leaves_keyboard as extern "C" fn(&Object, Sel) -> BOOL,
            );
            decl.add_method(
                sel!(draggingEntered:),
                dragging_entered as extern "C" fn(&Object, Sel, id) -> usize,
            );
            decl.add_method(
                sel!(draggingUpdated:),
                dragging_updated as extern "C" fn(&Object, Sel, id) -> usize,
            );
            decl.add_method(sel!(draggingExited:), dragging_exited as extern "C" fn(&Object, Sel, id));
            decl.add_method(
                sel!(prepareForDragOperation:),
                prepare_for_drag_operation as extern "C" fn(&Object, Sel, id) -> BOOL,
            );
            decl.add_method(
                sel!(performDragOperation:),
                perform_drag_operation as extern "C" fn(&Object, Sel, id) -> BOOL,
            );
            decl.add_method(
                sel!(concludeDragOperation:),
                conclude_drag_operation as extern "C" fn(&Object, Sel, id),
            );
            decl.add_method(
                sel!(viewDidMoveToWindow),
                full_screen::moved as extern "C" fn(&Object, Sel),
            );
            shell::watch_edit_menu(&mut decl);
            shell::answer_for_keys(&mut decl);
        }
        decl.register() as *const Class as usize
    });
    unsafe { &*(class as *const Class) }
}

/// A page that takes no pointer input anywhere takes no keyboard either: its
/// scripts would move the focus out of the window's message box.
extern "C" fn accepts_first_responder(this: &Object, selector: Sel) -> BOOL {
    if leaves_keyboard(this, selector) == YES { NO } else { YES }
}

/// Asked by the window whenever the view is to get the keyboard.
extern "C" fn leaves_keyboard(this: &Object, _: Sel) -> BOOL {
    let key = this as *const Object as usize;
    if full_screen::holds(this) {
        return NO;
    }
    if INPUT_REGIONS.with_borrow(|regions| regions.get(&key).is_some_and(Vec::is_empty)) { YES } else { NO }
}

// A drag from another application (Finder) belongs to the window: like the
// oracle's drop overlay, which covers every frame, the application takes
// dropped files wherever they land. WebKit registers every web view for
// dragged types, so without this a page over the window, such as the
// see-through plugin layer, would take the drop and ignore it. Drags that
// start inside the application keep going to the page, and a page that owns
// the window takes every drag itself.

/// The window when `info` is a drag from another application and the window
/// takes drags itself.
fn external_drag_window(this: &Object, info: id, selector: Sel) -> Option<id> {
    unsafe {
        let source: id = msg_send![info, draggingSource];
        if shell::drag(source == nil, shell::owns(this)) == shell::Drag::Page {
            return None;
        }
        let window: id = msg_send![this, window];
        if window == nil {
            return None;
        }
        let responds: BOOL = msg_send![window, respondsToSelector: selector];
        (responds == YES).then_some(window)
    }
}

extern "C" fn dragging_entered(this: &Object, selector: Sel, info: id) -> usize {
    unsafe {
        match external_drag_window(this, info, selector) {
            Some(window) => msg_send![window, draggingEntered: info],
            None => msg_send![super(this, class!(WKWebView)), draggingEntered: info],
        }
    }
}

extern "C" fn dragging_updated(this: &Object, selector: Sel, info: id) -> usize {
    unsafe {
        match external_drag_window(this, info, selector) {
            Some(window) => msg_send![window, draggingUpdated: info],
            None => msg_send![super(this, class!(WKWebView)), draggingUpdated: info],
        }
    }
}

extern "C" fn dragging_exited(this: &Object, selector: Sel, info: id) {
    unsafe {
        match external_drag_window(this, info, selector) {
            Some(window) => msg_send![window, draggingExited: info],
            None => msg_send![super(this, class!(WKWebView)), draggingExited: info],
        }
    }
}

extern "C" fn prepare_for_drag_operation(this: &Object, _: Sel, info: id) -> BOOL {
    unsafe {
        let source: id = msg_send![info, draggingSource];
        if shell::drag(source == nil, shell::owns(this)) == shell::Drag::Window {
            return YES;
        }
        msg_send![super(this, class!(WKWebView)), prepareForDragOperation: info]
    }
}

extern "C" fn perform_drag_operation(this: &Object, selector: Sel, info: id) -> BOOL {
    unsafe {
        match external_drag_window(this, info, selector) {
            Some(window) => msg_send![window, performDragOperation: info],
            None => {
                shell::paths::dropped(this, info);
                msg_send![super(this, class!(WKWebView)), performDragOperation: info]
            }
        }
    }
}

extern "C" fn conclude_drag_operation(this: &Object, selector: Sel, info: id) {
    unsafe {
        match external_drag_window(this, info, selector) {
            Some(window) => msg_send![window, concludeDragOperation: info],
            None => msg_send![super(this, class!(WKWebView)), concludeDragOperation: info],
        }
    }
}

extern "C" fn mouse_down(this: &Object, _: Sel, event: id) {
    unsafe {
        let window: id = msg_send![this, window];
        if window != nil {
            let _: BOOL = msg_send![window, makeFirstResponder: this];
        }
        let _: () = msg_send![super(this, class!(WKWebView)), mouseDown: event];
    }
}

/// Where a view leaves the wheel to the window under it.
#[derive(Default)]
struct WheelRegions {
    passed: Vec<NSRect>,
    /// Areas inside that scroll themselves: across, down.
    kept: Vec<(NSRect, bool, bool)>,
    /// The scroll gesture under way belongs to the window.
    passing: bool,
}

impl WheelRegions {
    /// Whether the window gets a turn of (`x`, `y`) at `at`. A gesture stays with
    /// whom it began, also while what is under the pointer moves.
    fn passes(&mut self, at: NSPoint, x: f64, y: f64, begins: bool) -> bool {
        if begins {
            let down = y.abs() >= x.abs();
            self.passing = self.passed.iter().any(|rect| holds(rect, at))
                && !self.kept.iter().any(|(rect, kept_x, kept_y)| holds(rect, at) && if down { *kept_y } else { *kept_x });
        }
        self.passing
    }
}

fn holds(rect: &NSRect, at: NSPoint) -> bool {
    at.x >= rect.origin.x
        && at.x < rect.origin.x + rect.size.width
        && at.y >= rect.origin.y
        && at.y < rect.origin.y + rect.size.height
}

/// Whether the scroll `event` at `local` goes to the window under the view `key`.
unsafe fn passes_wheel(key: usize, local: NSPoint, event: id) -> bool {
    unsafe {
        let x: f64 = msg_send![event, scrollingDeltaX];
        let y: f64 = msg_send![event, scrollingDeltaY];
        let phase: usize = msg_send![event, phase];
        let momentum: usize = msg_send![event, momentumPhase];
        // NSEventPhase: began 1, may begin 32. A wheel without phases is a
        // gesture a turn. One that may begin says no direction yet.
        let begins = momentum == 0 && (phase == 0 || phase & (1 | 32) != 0);
        WHEEL_REGIONS.with_borrow_mut(|regions| {
            regions.get_mut(&key).is_some_and(|regions| regions.passes(local, x, y, begins))
        })
    }
}

extern "C" fn hit_test(this: &Object, _: Sel, point: NSPoint) -> id {
    unsafe {
        if full_screen::holds(this) {
            return msg_send![super(this, class!(WKWebView)), hitTest: point];
        }
        let superview: id = msg_send![this, superview];
        let local: NSPoint = msg_send![this, convertPoint: point fromView: superview];
        let key = this as *const Object as usize;
        let in_hole = HOLES.with_borrow(|holes| {
            holes.get(&key).is_some_and(|rects| {
                rects.iter().any(|rect| {
                    local.x >= rect.origin.x
                        && local.x <= rect.origin.x + rect.size.width
                        && local.y >= rect.origin.y
                        && local.y <= rect.origin.y + rect.size.height
                })
            })
        });
        let inside_input = INPUT_REGIONS.with_borrow(|regions| {
            regions.get(&key).is_none_or(|rects| {
                rects.iter().any(|rect| {
                    local.x >= rect.origin.x
                        && local.x < rect.origin.x + rect.size.width
                        && local.y >= rect.origin.y
                        && local.y < rect.origin.y + rect.size.height
                })
            })
        });
        let outside_input = !inside_input;
        let application: id = msg_send![class!(NSApplication), sharedApplication];
        let event: id = if application == nil { nil } else { msg_send![application, currentEvent] };
        let event_type: usize = if event == nil { 0 } else { msg_send![event, type] };
        let buttons: usize = msg_send![class!(NSEvent), pressedMouseButtons];
        // NSEventType: left/right/other mouse down = 1/3/25, up = 2/4/26.
        let mouse_down = matches!(event_type, 1 | 3 | 25);
        let mouse_up = matches!(event_type, 2 | 4 | 26);
        if mouse_down && inside_input && !in_hole {
            POINTER_CAPTURE.with_borrow_mut(|capture| capture.insert(key, true));
        }
        let captured = POINTER_CAPTURE.with_borrow(|capture| capture.get(&key).copied().unwrap_or(false));
        if mouse_up || buttons == 0 {
            POINTER_CAPTURE.with_borrow_mut(|capture| capture.remove(&key));
        }
        let capture_active = captured && (buttons != 0 || mouse_up);
        if in_hole || (outside_input && !capture_active) {
            return nil;
        }
        // NSEventTypeScrollWheel
        if event_type == 22 && passes_wheel(key, local, event) {
            return nil;
        }
        msg_send![super(this, class!(WKWebView)), hitTest: point]
    }
}
pub use super::holes::holes;
use super::missed::{Missed, untitled};
use super::model::{BrowserAddressFailure, BrowserTarget, parse_browser_address};

pub enum Event {
    Changed {
        loading: bool,
        error: Option<BrowserLoadError>,
    },
    /// A guest page has another address, title, or way back or forward, which it
    /// may also get without a load.
    Moved,
    Popup(String),
    /// The page's process ended, and its content with it.
    Crashed,
    PolicyInstalled(bool),
    /// The annotator's reply to `command`: its status JSON, or for `Collect`
    /// the Markdown of every mark (empty with none). `None` when the page
    /// refused the script (a PDF, an error page) or no annotator is running.
    Annotate {
        command: Annotate,
        reply: Option<String>,
    },
    /// Reply to an `evaluate` call: the JavaScript string result, or `None`
    /// for null, undefined, a non-string value or a script error.
    Script { id: u64, reply: Option<String> },
}

/// Which origin navigations may leave or enter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavigationPolicy {
    /// A guest page: the owning application's origin is blocked.
    Guest,
    /// An application-owned page: navigation stays on the exact Host origin.
    HostLocked,
    /// A local file preview: the main frame stays on `file:` URLs inside the
    /// folder the view was opened on.
    LocalFile,
}

/// A command for the page annotator (`annotate.js`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Annotate {
    Start,
    Stop,
    Pause(bool),
    /// Take (`true`) or leave the pointer to the page.
    Pick(bool),
    /// The app's toolbar rect over the page, as the JSON `{x,y,w,h}` in
    /// viewport pixels passed in `labels`, or `null`. Replies `null`.
    Block,
    Clear,
    Status,
    /// Every mark as Markdown; the annotator keeps them.
    Copy,
    /// Every mark as Markdown, for the composer.
    Collect,
}

impl Annotate {
    /// The script for this command. Only `Start` installs the annotator; the
    /// others answer `null` once a navigation has removed it.
    fn script(self, labels: &str) -> String {
        let call = match self {
            Self::Start => return format!("{ANNOTATE_JS}\n__dshAnnotate.start({labels})"),
            Self::Stop => "stop()",
            Self::Pause(true) => "pause(true)",
            Self::Pause(false) => "pause(false)",
            Self::Pick(true) => "pick(true)",
            Self::Pick(false) => "pick(false)",
            Self::Block => return format!("globalThis.__dshAnnotate ? __dshAnnotate.block({labels}) : null"),
            Self::Clear => "clear()",
            Self::Status => "status()",
            Self::Copy | Self::Collect => "collect()",
        };
        format!("globalThis.__dshAnnotate ? __dshAnnotate.{call} : null")
    }
}

/// The annotator's script; it installs `__dshAnnotate` once per page.
const ANNOTATE_JS: &str = include_str!("annotate.js");
const BRIDGE_CHANNEL: &str = "dshBridge";
const MAX_BRIDGE_MESSAGE_BYTES: usize = 256 * 1024;

struct ScriptBridge {
    path: String,
    sender: async_channel::Sender<String>,
    /// For a page that can own the window.
    shell: Option<Shell>,
}

struct Delegate {
    /// Whether the page may use the microphone without asking in the page.
    microphone: bool,
    events: async_channel::Sender<Event>,
    host: Url,
    policy: NavigationPolicy,
    navigation: id,
    missed: Missed,
    bridge: Option<ScriptBridge>,
    /// The folder a [`NavigationPolicy::LocalFile`] view may show.
    file_root: Option<String>,
    /// For a page that can own the window.
    desk: Option<shell::Desk>,
}

/// Whether `raw` is a `file:` URL inside the folder `root`.
fn inside_file_root(raw: &str, root: &str) -> bool {
    let Ok(url) = Url::parse(raw) else {
        return false;
    };
    let Ok(path) = url.to_file_path() else {
        return false;
    };
    let root = std::path::Path::new(root);
    url.scheme() == "file" && path.starts_with(root)
}

pub struct WebKit {
    view: id,
    delegate: id,
    configuration: StrongPtr,
    visible: bool,
    policy_ready: Option<bool>,
    pending: Option<String>,
    /// A local file to show once the block rules are installed.
    pending_file: Option<String>,
    mask_key: String,
    /// Radius and which bottom corners (left, right) are rounded.
    corners: Option<(f32, bool, bool)>,
    /// The annotator's content world. WebKit tears a world down, scripts and
    /// all, once nothing holds it, so the view keeps it for its lifetime.
    annotate_world: StrongPtr,
    /// Cookie header sent on the first document request while WebKit's cookie
    /// store finishes installing it for later subresources and RPCs.
    initial_cookie: Option<String>,
    has_script_bridge: bool,
    scheme: scheme::Scheme,
}

#[derive(Default)]
struct WebKitStores(HashMap<String, StrongPtr>);

impl Global for WebKitStores {}

fn same_origin(url: &Url, host: &Url) -> bool {
    url.scheme() == host.scheme()
        && url.host_str() == host.host_str()
        && url.port_or_known_default() == host.port_or_known_default()
}

/// Whether a page of the application may show `raw` in a frame. As in a
/// browser, that is any site, and what the page wrote itself: `srcdoc`, an empty
/// frame it then fills, `blob:` and `data:`. A frame gets neither the bridge nor
/// the microphone, and what it opens in the page's place goes to the browser.
fn framed(raw: &str) -> bool {
    matches!(raw, "about:srcdoc" | "about:blank")
        || Url::parse(raw).is_ok_and(|url| matches!(url.scheme(), "http" | "https" | "blob" | "data"))
}

fn allowed(raw: &str, host: &Url, policy: NavigationPolicy) -> bool {
    let Ok(url) = Url::parse(raw) else {
        return false;
    };
    match policy {
        NavigationPolicy::LocalFile => false,
        NavigationPolicy::HostLocked => same_origin(&url, host),
        NavigationPolicy::Guest => {
            parse_browser_address(raw, Some(host.as_str())).is_ok()
                && !(url.port() == host.port()
                    && (url.host_str() == host.host_str()
                        || matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))))
        }
    }
}

unsafe fn string(value: id) -> Option<String> {
    if value == nil {
        return None;
    }
    let bytes: *const c_char = unsafe { msg_send![value, UTF8String] };
    (!bytes.is_null()).then(|| unsafe { CStr::from_ptr(bytes).to_string_lossy().into_owned() })
}

unsafe fn url(value: id) -> Option<String> {
    if value == nil {
        return None;
    }
    unsafe { string(msg_send![value, absoluteString]) }
}

unsafe fn delegate(this: &Object) -> *mut Delegate {
    unsafe { (*this.get_ivar::<*mut c_void>("state")).cast() }
}

unsafe fn delegate_ref(this: &Object) -> Option<&Delegate> {
    let state = unsafe { delegate(this) };
    (!state.is_null()).then(|| unsafe { &*state })
}

unsafe fn delegate_mut(this: &Object) -> Option<&mut Delegate> {
    let state = unsafe { delegate(this) };
    (!state.is_null()).then(|| unsafe { &mut *state })
}

fn accepts_bridge_message(source: &str, main_frame: bool, host: &Url, path: &str) -> bool {
    main_frame
        && allowed(source, host, NavigationPolicy::HostLocked)
        && Url::parse(source).is_ok_and(|source| source.path() == path)
}

extern "C" fn script_message(this: &Object, _: Sel, _: id, message: id) {
    unsafe {
        let Some(state) = delegate_ref(this) else { return };
        let Some(bridge) = &state.bridge else { return };
        let frame: id = msg_send![message, frameInfo];
        let main: BOOL = msg_send![frame, isMainFrame];
        let request: id = msg_send![frame, request];
        let Some(source) = url(msg_send![request, URL]) else { return };
        if !accepts_bridge_message(&source, main == YES, &state.host, &bridge.path) {
            return;
        }
        let body: id = msg_send![message, body];
        let is_string: BOOL = msg_send![body, isKindOfClass: class!(NSString)];
        if is_string != YES {
            return;
        }
        let bytes: usize = msg_send![body, lengthOfBytesUsingEncoding: 4usize];
        if (1..=MAX_BRIDGE_MESSAGE_BYTES).contains(&bytes)
            && let Some(body) = string(body)
        {
            let _ = bridge.sender.try_send(body);
        }
    }
}

/// WKPermissionDecision: what a page's request for a camera or microphone gets.
#[derive(Debug, PartialEq, Eq)]
#[repr(isize)]
enum Capture {
    /// WebKit asks the person.
    Ask = 0,
    /// No question in the page. macOS still asks for the application.
    Grant = 1,
    Deny = 2,
}

/// The original's desktop shell gives its page the microphone alone, and
/// refuses the rest without a word; so does a page that owns the window.
fn capture(state: &Delegate, main_frame: bool, kind: isize, origin: &str) -> Capture {
    // WKMediaCaptureTypeMicrophone = 1.
    let own = main_frame && kind == 1 && Url::parse(origin).is_ok_and(|origin| same_origin(&origin, &state.host));
    let owner = state.desk.as_ref().is_some_and(shell::Desk::owns);
    match (own && (owner || state.microphone), owner) {
        (true, _) => Capture::Grant,
        (false, true) => Capture::Deny,
        (false, false) => Capture::Ask,
    }
}

extern "C" fn media_capture(
    this: &Object, _: Sel, _: id, origin: id, frame: id, kind: isize, reply: *const c_void,
) {
    unsafe {
        let main: BOOL = msg_send![frame, isMainFrame];
        let scheme = string(msg_send![origin, protocol]).unwrap_or_default();
        let name = string(msg_send![origin, host]).unwrap_or_default();
        let port: isize = msg_send![origin, port];
        let port = if port > 0 { format!(":{port}") } else { String::new() };
        let answer = delegate_ref(this)
            .map_or(Capture::Ask, |state| capture(state, main == YES, kind, &format!("{scheme}://{name}{port}")));
        (*(reply.cast::<Block<(isize,), ()>>())).call((answer as isize,));
    }
}

extern "C" fn policy(this: &Object, _: Sel, _: id, action: id, reply: *const c_void) {
    unsafe {
        let Some(state) = delegate_mut(this) else { return };
        let request: id = msg_send![action, request];
        let frame: id = msg_send![action, targetFrame];
        let main: BOOL = if frame == nil {
            YES
        } else {
            msg_send![frame, isMainFrame]
        };
        let main = main == YES;
        let destination = url(msg_send![request, URL]);
        let permitted = match state.policy {
            NavigationPolicy::Guest if !main => true,
            NavigationPolicy::HostLocked if !main && destination.as_deref().is_some_and(framed) => true,
            NavigationPolicy::LocalFile => destination.as_deref().is_some_and(|url| {
                state
                    .file_root
                    .as_deref()
                    .is_some_and(|root| inside_file_root(url, root))
            }),
            _ => destination
                .as_deref()
                .is_some_and(|url| allowed(url, &state.host, state.policy)),
        };
        let download: BOOL = msg_send![action, shouldPerformDownload];
        let permitted = permitted && download == NO;
        if permitted && main && state.policy == NavigationPolicy::Guest {
            let kind: isize = msg_send![action, navigationType];
            // WKNavigationTypeBackForward, Reload and FormResubmitted.
            state.missed.ask(if matches!(kind, 2..=4) { None } else { fetched_address(action) });
        }
        (*(reply.cast::<Block<(isize,), ()>>())).call((isize::from(permitted),));
    }
}

/// The address of a navigation that sends nothing.
unsafe fn fetched_address(action: id) -> Option<String> {
    unsafe {
        let request: id = msg_send![action, request];
        let body: id = msg_send![request, HTTPBody];
        let stream: id = msg_send![request, HTTPBodyStream];
        let method = string(msg_send![request, HTTPMethod]);
        if body == nil && stream == nil && method.as_deref() == Some("GET") {
            url(msg_send![request, URL])
        } else {
            None
        }
    }
}

extern "C" fn popup(this: &Object, _: Sel, _: id, _: id, action: id, _: id) -> id {
    unsafe {
        let Some(state) = delegate_ref(this) else { return nil };
        if let Some(url) = fetched_address(action)
            && allowed(&url, &state.host, state.policy)
        {
            let _ = state.events.try_send(Event::Popup(url));
        }
        nil
    }
}

extern "C" fn started(this: &Object, _: Sel, _: id, navigation: id) {
    unsafe {
        let Some(state) = delegate_mut(this) else { return };
        state.navigation = navigation;
        state.missed.start();
        let _ = state.events.try_send(Event::Changed {
            loading: true,
            error: None,
        });
    }
}

extern "C" fn changed(this: &Object, selector: Sel, _: id, navigation: id) {
    unsafe {
        let Some(state) = delegate_mut(this) else { return };
        if state.navigation == navigation {
            if selector == sel!(webView:didCommitNavigation:) {
                state.missed.arrive();
            }
            let _ = state.events.try_send(Event::Changed {
                loading: selector != sel!(webView:didFinishNavigation:),
                error: None,
            });
        }
    }
}

extern "C" fn failed(this: &Object, selector: Sel, _: id, navigation: id, error: id) {
    unsafe {
        let Some(state) = delegate_mut(this) else { return };
        let code: isize = msg_send![error, code];
        if state.navigation == navigation && code != -999 {
            // 102: the answer was a download, and the page stays.
            if selector == sel!(webView:didFailProvisionalNavigation:withError:) && code != 102 {
                state.missed.fail();
            }
            let _ = state.events.try_send(Event::Changed {
                loading: false,
                error: Some(BrowserLoadError {
                    code: i32::try_from(code).ok(),
                    description: string(msg_send![error, localizedDescription]),
                }),
            });
        }
    }
}

extern "C" fn observed(this: &Object, _: Sel, _: id, _: id, _: id, _: *mut c_void) {
    unsafe {
        if let Some(state) = delegate_ref(this) {
            let _ = state.events.try_send(Event::Moved);
        }
    }
}

/// Let `delegate` hear of what a site changes without a load, or no longer.
unsafe fn observe(view: id, delegate: id, on: bool) {
    unsafe {
        for key in ["URL", "title", "canGoBack", "canGoForward"] {
            let key = ns_string(key);
            if on {
                let _: () = msg_send![view, addObserver: delegate forKeyPath: key options: 0usize context: std::ptr::null_mut::<c_void>()];
            } else {
                let _: () = msg_send![view, removeObserver: delegate forKeyPath: key];
            }
        }
    }
}

extern "C" fn crashed(this: &Object, _: Sel, _: id) {
    unsafe {
        if let Some(state) = delegate_ref(this) {
            if let Some(desk) = &state.desk {
                desk.dismiss();
            }
            let _ = state.events.try_send(Event::Crashed);
        }
    }
}

extern "C" fn challenge(_: &Object, _: Sel, _: id, challenge: id, reply: *const c_void) {
    unsafe {
        let space: id = msg_send![challenge, protectionSpace];
        let method = string(msg_send![space, authenticationMethod]);
        let disposition = if method.as_deref() == Some("NSURLAuthenticationMethodServerTrust") {
            1
        } else {
            2
        };
        (*(reply.cast::<Block<(isize, id), ()>>())).call((disposition, nil));
    }
}

fn delegate_class() -> &'static Class {
    static CLASS: OnceLock<&Class> = OnceLock::new();
    CLASS.get_or_init(|| unsafe {
        let mut decl = ClassDecl::new("DSHBrowserWebKitDelegate", class!(NSObject)).unwrap();
        decl.add_ivar::<*mut c_void>("state");
        if let Some(protocol) = Protocol::get("WKScriptMessageHandler") {
            decl.add_protocol(protocol);
        }
        decl.add_method(
            sel!(userContentController:didReceiveScriptMessage:),
            script_message as extern "C" fn(&Object, Sel, id, id),
        );
        decl.add_method(
            sel!(webView:decidePolicyForNavigationAction:decisionHandler:),
            policy as extern "C" fn(&Object, Sel, id, id, *const c_void),
        );
        decl.add_method(
            sel!(webView:createWebViewWithConfiguration:forNavigationAction:windowFeatures:),
            popup as extern "C" fn(&Object, Sel, id, id, id, id) -> id,
        );
        decl.add_method(
            sel!(webView:requestMediaCapturePermissionForOrigin:initiatedByFrame:type:decisionHandler:),
            media_capture as extern "C" fn(&Object, Sel, id, id, id, isize, *const c_void),
        );
        decl.add_method(
            sel!(observeValueForKeyPath:ofObject:change:context:),
            observed as extern "C" fn(&Object, Sel, id, id, id, *mut c_void),
        );
        decl.add_method(
            sel!(webViewWebContentProcessDidTerminate:),
            crashed as extern "C" fn(&Object, Sel, id),
        );
        decl.add_method(
            sel!(webView:didStartProvisionalNavigation:),
            started as extern "C" fn(&Object, Sel, id, id),
        );
        for selector in [
            sel!(webView:didReceiveServerRedirectForProvisionalNavigation:),
            sel!(webView:didCommitNavigation:),
            sel!(webView:didFinishNavigation:),
        ] {
            decl.add_method(selector, changed as extern "C" fn(&Object, Sel, id, id));
        }
        for selector in [
            sel!(webView:didFailNavigation:withError:),
            sel!(webView:didFailProvisionalNavigation:withError:),
        ] {
            decl.add_method(selector, failed as extern "C" fn(&Object, Sel, id, id, id));
        }
        decl.add_method(
            sel!(webView:didReceiveAuthenticationChallenge:completionHandler:),
            challenge as extern "C" fn(&Object, Sel, id, id, *const c_void),
        );
        decl.register()
    })
}

unsafe fn ns_string(text: &str) -> id {
    let value = CString::new(text).unwrap_or_else(|_| CString::new("").unwrap());
    unsafe { msg_send![class!(NSString), stringWithUTF8String: value.as_ptr()] }
}

/// Install the standard Edit menu whose key equivalents AppKit forwards down
/// the responder chain. Without it a menu-less GPUI process gives WKWebView no
/// paste/copy/select-all commands.
pub fn install_edit_menu() {
    static INSTALLED: OnceLock<()> = OnceLock::new();
    INSTALLED.get_or_init(|| unsafe {
        let application: id = msg_send![class!(NSApplication), sharedApplication];
        if application == nil {
            return;
        }
        let existing: id = msg_send![application, mainMenu];
        if existing != nil {
            return;
        }

        let main_menu: id = msg_send![class!(NSMenu), new];
        let application_menu: id = msg_send![class!(NSMenu), new];
        let application_item: id = msg_send![class!(NSMenuItem), new];
        let _: () = msg_send![application_item, setSubmenu: application_menu];
        let _: () = msg_send![main_menu, addItem: application_item];

        let edit_title = ns_string("Edit");
        let edit_menu: id = msg_send![class!(NSMenu), alloc];
        let edit_menu: id = msg_send![edit_menu, initWithTitle: edit_title];
        for (title, action, key, shift) in [
            ("Undo", sel!(undo:), "z", false),
            ("Redo", sel!(redo:), "z", true),
            ("Cut", sel!(cut:), "x", false),
            ("Copy", sel!(copy:), "c", false),
            ("Paste", sel!(paste:), "v", false),
            ("Select All", sel!(selectAll:), "a", false),
        ] {
            let item: id = msg_send![class!(NSMenuItem), alloc];
            let item: id = msg_send![item, initWithTitle: ns_string(title) action: action keyEquivalent: ns_string(key)];
            let mut mask = NSEventModifierFlags::NSCommandKeyMask;
            if shift {
                mask |= NSEventModifierFlags::NSShiftKeyMask;
            }
            let _: () = msg_send![item, setKeyEquivalentModifierMask: mask];
            let _: () = msg_send![item, setAllowsAutomaticKeyEquivalentLocalization: NO];
            let _: () = msg_send![edit_menu, addItem: item];
            let _: () = msg_send![item, release];
        }
        let edit_item: id = msg_send![class!(NSMenuItem), new];
        let _: () = msg_send![edit_item, setSubmenu: edit_menu];
        let _: () = msg_send![main_menu, addItem: edit_item];
        let _: () = msg_send![application, setMainMenu: main_menu];
    });
}

/// Install a Cookie header's pairs in the web view's isolated store. The
/// values stay in WebKit-owned memory; they are never logged or exposed here.
unsafe fn install_cookies(configuration: id, host: &Url, cookie_header: &str, session_only: bool) {
    unsafe {
        let store: id = msg_send![configuration, websiteDataStore];
        let cookie_store: id = msg_send![store, httpCookieStore];
        if cookie_store == nil {
            return;
        }
        let Some(domain) = host.host_str() else {
            return;
        };
        for pair in cookie_header.split(';') {
            let pair = pair.trim();
            let Some((name, value)) = pair.split_once('=') else {
                continue;
            };
            if name.is_empty() {
                continue;
            }
            let properties: id = msg_send![class!(NSMutableDictionary), new];
            for (key, object) in [
                ("Name", name),
                ("Value", value),
                ("Domain", domain),
                ("Path", "/"),
            ] {
                let key = ns_string(key);
                let object = ns_string(object);
                let _: () = msg_send![properties, setObject: object forKey: key];
            }
            if session_only {
                let key = ns_string("Discard");
                let value = ns_string("TRUE");
                let _: () = msg_send![properties, setObject: value forKey: key];
            }
            let cookie: id = msg_send![class!(NSHTTPCookie), cookieWithProperties: properties];
            let _: () = msg_send![properties, release];
            if cookie == nil {
                continue;
            }
            let session: BOOL = msg_send![cookie, isSessionOnly];
            if session_only && session != YES {
                continue;
            }
            let completion = ConcreteBlock::new(|| {}).copy();
            let _: () = msg_send![cookie_store, setCookie: cookie completionHandler: &*completion];
        }
    }
}

impl WebKit {
    pub fn new(
        host: Url,
        workspace: &str,
        events: async_channel::Sender<Event>,
        cx: &mut App,
    ) -> Self {
        Self::with_policy(host, workspace, events, cx, NavigationPolicy::Guest, None, None, false)
    }

    /// A view locked to `host`; `cookie_header` is installed in its
    /// non-persistent store before the first load.
    pub fn host_locked(
        host: Url,
        workspace: &str,
        events: async_channel::Sender<Event>,
        cx: &mut App,
        cookie_header: &str,
    ) -> Self {
        Self::with_policy(
            host,
            workspace,
            events,
            cx,
            NavigationPolicy::HostLocked,
            Some(cookie_header),
            None,
            false,
        )
    }

    /// The page at `path` of `host` that runs voice calls: it may use the
    /// microphone and plays sound without a click in the page. What it posts
    /// arrives on `bridge`.
    pub fn host_voice(
        host: Url,
        path: &str,
        events: async_channel::Sender<Event>,
        bridge: async_channel::Sender<String>,
        cx: &mut App,
        cookie_header: &str,
    ) -> Self {
        let page = Self::with_policy(
            host,
            "voice",
            events,
            cx,
            NavigationPolicy::HostLocked,
            Some(cookie_header),
            Some(ScriptBridge { path: path.to_owned(), sender: bridge, shell: None }),
            true,
        );
        page.transparent();
        page
    }

    /// The shared application runtime. Only this carrier uses a persistent
    /// WebKit store; its Host authentication cookie remains session-only.
    /// `shell` is for a page the person uses: one that owns the window, or the
    /// boxes of plugins in it.
    pub fn host_overlay(
        host: Url,
        path: &str,
        events: async_channel::Sender<Event>,
        bridge: async_channel::Sender<String>,
        cx: &mut App,
        cookie_header: &str,
        shell: Option<Shell>,
    ) -> Self {
        let page = Self::with_policy(
            host,
            "",
            events,
            cx,
            NavigationPolicy::HostLocked,
            Some(cookie_header),
            Some(ScriptBridge { path: path.to_owned(), sender: bridge, shell }),
            false,
        );
        page.transparent();
        page
    }

    #[allow(clippy::too_many_arguments)]
    fn with_policy(
        host: Url,
        workspace: &str,
        events: async_channel::Sender<Event>,
        cx: &mut App,
        policy: NavigationPolicy,
        cookie_header: Option<&str>,
        mut bridge: Option<ScriptBridge>,
        microphone: bool,
    ) -> Self {
        ensure_framework();
        install_edit_menu();
        unsafe {
            let shell = bridge.as_mut().and_then(|bridge| bridge.shell.take());
            let has_desk = shell.is_some();
            let has_script_bridge = bridge.is_some();
            let persistent = has_script_bridge && !microphone;
            let store = if persistent {
                let store: id = msg_send![class!(WKWebsiteDataStore), defaultDataStore];
                StrongPtr::retain(store)
            } else {
                cx
                .default_global::<WebKitStores>()
                .0
                .entry(workspace.to_owned())
                .or_insert_with(|| {
                    let store: id = msg_send![class!(WKWebsiteDataStore), nonPersistentDataStore];
                    StrongPtr::retain(store)
                })
                .clone()
            };
            let configuration: id = msg_send![class!(WKWebViewConfiguration), new];
            let controller: id = msg_send![configuration, userContentController];
            let retained: id = msg_send![controller, retain];
            let policy_events = events.clone();
            let completion = ConcreteBlock::new(move |rules: id, _: id| {
                if rules != nil {
                    let _: () = msg_send![retained, addContentRuleList: rules];
                }
                let _: () = msg_send![retained, release];
                let _ = policy_events.try_send(Event::PolicyInstalled(rules != nil));
            })
            .copy();
            let port = host
                .port()
                .map_or_else(String::new, |port| format!(":{port}"));
            let rules = [
                host.host_str().unwrap_or_default(),
                "localhost",
                "127.0.0.1",
                "[::1]",
            ]
            .into_iter()
            .map(|host| {
                host.replace('.', "\\.")
                    .replace('[', "\\[")
                    .replace(']', "\\]")
            })
            .map(|host| format!("^[a-z]+://{host}{port}/"))
            .chain(std::iter::once("^[a-z]+://[^/]*@".to_owned()))
            .map(|filter| {
                serde_json::json!({
                    "trigger": { "url-filter": filter },
                    "action": { "type": "block" }
                })
            })
            .collect::<Vec<_>>();
            let rules = serde_json::to_string(&rules).unwrap();
            let rules = CString::new(rules).unwrap();
            let json: id = msg_send![class!(NSString), stringWithUTF8String: rules.as_ptr()];
            let name = CString::new(format!("dsh-guest-host{port}")).unwrap();
            let name: id = msg_send![class!(NSString), stringWithUTF8String: name.as_ptr()];
            // A local file's scripts are kept from the app's own Host too.
            if policy != NavigationPolicy::HostLocked {
                let list_store: id = msg_send![class!(WKContentRuleListStore), defaultStore];
                let _: () = msg_send![list_store, compileContentRuleListForIdentifier: name encodedContentRuleList: json completionHandler: &*completion];
            } else {
                let _: () = msg_send![retained, release];
                let _ = events.try_send(Event::PolicyInstalled(true));
            }
            let store = *store;
            let _: () = msg_send![configuration, setWebsiteDataStore: store];
            if let Some(cookie_header) = cookie_header {
                install_cookies(configuration, &host, cookie_header, has_script_bridge);
            }
            if microphone {
                // WKAudiovisualMediaTypeNone: no kind of media waits for a click.
                let _: () = msg_send![configuration, setMediaTypesRequiringUserActionForPlayback: 0usize];
            }
            let (view_class, delegate_class) = match &shell {
                Some(_) => (shell::view_class(), shell::delegate_class()),
                None => (web_view_class(), delegate_class()),
            };
            let view: id = msg_send![view_class, alloc];
            let frame = NSRect::new(NSPoint::new(0., 0.), NSSize::new(0., 0.));
            let view: id = msg_send![view, initWithFrame: frame configuration: configuration];
            let delegate: id = msg_send![delegate_class, new];
            (*delegate).set_ivar(
                "state",
                Box::into_raw(Box::new(Delegate {
                    microphone,
                    events,
                    host: host.clone(),
                    policy,
                    navigation: nil,
                    missed: Missed::default(),
                    bridge,
                    file_root: None,
                    desk: shell.map(shell::Desk::new),
                }))
                .cast::<c_void>(),
            );
            let _: () = msg_send![view, setNavigationDelegate: delegate];
            let _: () = msg_send![view, setUIDelegate: delegate];
            if policy == NavigationPolicy::Guest {
                observe(view, delegate, true);
            }
            if has_script_bridge {
                let name = ns_string(BRIDGE_CHANNEL);
                let _: () = msg_send![controller, addScriptMessageHandler: delegate name: name];
            }
            if has_desk {
                shell::drags::install(controller, delegate);
                full_screen::allow(configuration);
                engine::complete(configuration);
            }
            let _: () = msg_send![view, setHidden: YES];
            let name = CString::new("dsh-annotate").unwrap();
            let name: id = msg_send![class!(NSString), stringWithUTF8String: name.as_ptr()];
            let world: id = msg_send![class!(WKContentWorld), worldWithName: name];
            Self {
                view,
                delegate,
                configuration: StrongPtr::new(configuration),
                visible: false,
                policy_ready: None,
                pending: None,
                pending_file: None,
                mask_key: String::new(),
                corners: None,
                annotate_world: StrongPtr::retain(world),
                initial_cookie: cookie_header.map(str::to_owned),
                has_script_bridge,
                scheme: scheme::Scheme::new(view, cx),
            }
        }
    }

    pub fn present(&mut self, bounds: Bounds<Pixels>, window: &Window) {
        if self.full_screen() {
            return;
        }
        if f32::from(bounds.size.width) <= 0. || f32::from(bounds.size.height) <= 0. {
            self.hide();
            return;
        }
        let Ok(handle) = HasWindowHandle::window_handle(window) else {
            return;
        };
        let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
            return;
        };
        let parent = handle.ns_view.as_ptr().cast::<Object>();
        unsafe {
            let existing: id = msg_send![self.view, superview];
            if existing != parent {
                let _: () = msg_send![parent, addSubview: self.view];
            }
            let flipped: BOOL = msg_send![parent, isFlipped];
            let parent_bounds: NSRect = msg_send![parent, bounds];
            let x = f64::from(f32::from(bounds.left()));
            let top = f64::from(f32::from(bounds.top()));
            let width = f64::from(f32::from(bounds.size.width));
            let height = f64::from(f32::from(bounds.size.height));
            let y = if flipped == YES {
                top
            } else {
                parent_bounds.size.height - top - height
            };
            let frame = NSRect::new(NSPoint::new(x, y), NSSize::new(width, height));
            let _: () = msg_send![self.view, setFrame: frame];
            let _: () = msg_send![self.view, setHidden: NO];
            // Showing the page leaves the keyboard where it is; a click in the
            // page focuses it.
            self.visible = true;
        }
    }

    /// Give the page the keyboard, where it is on screen.
    pub fn focus(&self) {
        if self.visible {
            // It was out of sight until now.
            INPUT_REGIONS.with_borrow_mut(|regions| regions.retain(|view, rects| *view != self.view as usize || !rects.is_empty()));
            unsafe {
                let window: id = msg_send![self.view, window];
                let _: BOOL = msg_send![window, makeFirstResponder: self.view];
            }
        }
    }

    /// Cut `covers` (window coordinates, each with a corner radius) out of
    /// the page shown at `bounds`, so GPUI menus, tooltips and toolbars drawn
    /// there stay visible and take the clicks there. Unchanged covers keep the
    /// current mask.
    pub fn cut_out(&mut self, bounds: Bounds<Pixels>, covers: &[(Bounds<Pixels>, f32)]) {
        if self.full_screen() {
            return;
        }
        let rects = holes(&bounds, covers);
        let key = format!("{bounds:?} {rects:?}");
        if self.mask_key == key {
            return;
        }
        self.mask_key = key;
        let view_key = self.view as usize;
        unsafe {
            let _: () = msg_send![self.view, setWantsLayer: YES];
            let layer: id = msg_send![self.view, layer];
            if layer == nil {
                return;
            }
            if rects.is_empty() {
                HOLES.with_borrow_mut(|holes| holes.remove(&view_key));
                let _: () = msg_send![layer, setMask: nil];
                return;
            }
            let view_flipped: BOOL = msg_send![self.view, isFlipped];
            let width = f64::from(f32::from(bounds.size.width));
            let height = f64::from(f32::from(bounds.size.height));
            let path = CGPathCreateMutable();
            CGPathAddRect(
                path,
                std::ptr::null(),
                NSRect::new(NSPoint::new(0., 0.), NSSize::new(width, height)),
            );
            let mut holes = Vec::with_capacity(rects.len());
            for (rect, radius) in &rects {
                let x = f64::from(f32::from(rect.left() - bounds.left()));
                let top = f64::from(f32::from(rect.top() - bounds.top()));
                let w = f64::from(f32::from(rect.size.width));
                let h = f64::from(f32::from(rect.size.height));
                // The mask uses the web view's own coordinates, top-down when it is flipped.
                let y = if view_flipped == YES { top } else { height - top - h };
                let hole = NSRect::new(NSPoint::new(x, y), NSSize::new(w, h));
                let radius = f64::from(*radius).min(w / 2.0).min(h / 2.0);
                if radius > 0.0 {
                    CGPathAddRoundedRect(path, std::ptr::null(), hole, radius, radius);
                } else {
                    CGPathAddRect(path, std::ptr::null(), hole);
                }
                holes.push(hole);
            }
            HOLES.with_borrow_mut(|all| all.insert(view_key, holes));
            let mask: id = msg_send![class!(CAShapeLayer), layer];
            let frame = NSRect::new(NSPoint::new(0., 0.), NSSize::new(width, height));
            let _: () = msg_send![mask, setFrame: frame];
            let _: () = msg_send![mask, setPath: path];
            let rule = CString::new("even-odd").unwrap();
            let rule: id = msg_send![class!(NSString), stringWithUTF8String: rule.as_ptr()];
            let _: () = msg_send![mask, setFillRule: rule];
            let _: () = msg_send![layer, setMask: mask];
            CGPathRelease(path);
        }
    }

    /// Round the page's bottom-left and bottom-right corners by `radius`, so
    /// it follows a rounded container the native view would otherwise square off.
    pub fn round_bottom(&mut self, radius: f32, left: bool, right: bool) {
        let wanted = Some((radius, left, right));
        if self.corners == wanted {
            return;
        }
        self.corners = wanted;
        unsafe {
            let _: () = msg_send![self.view, setWantsLayer: YES];
            let layer: id = msg_send![self.view, layer];
            if layer == nil {
                return;
            }
            // kCALayerMinXMinYCorner = 1, MaxXMinY = 2, MinXMaxY = 4, MaxXMaxY = 8;
            // the bottom is MaxY in a flipped layer.
            let flipped: BOOL = msg_send![layer, contentsAreFlipped];
            let (bottom_left, bottom_right): (u64, u64) = if flipped == YES { (4, 8) } else { (1, 2) };
            let corners = if left { bottom_left } else { 0 } | if right { bottom_right } else { 0 };
            let _: () = msg_send![layer, setCornerRadius: if corners == 0 { 0.0 } else { f64::from(radius) }];
            let _: () = msg_send![layer, setMaskedCorners: corners];
            let _: () = msg_send![layer, setMasksToBounds: if corners == 0 { NO } else { YES }];
        }
    }

    /// Make the page background transparent so GPUI remains visible wherever
    /// the document itself paints nothing.
    pub fn transparent(&self) {
        unsafe {
            let _: () = msg_send![self.view, setOpaque: NO];
            let key = ns_string("drawsBackground");
            let value: id = msg_send![class!(NSNumber), numberWithBool: NO];
            let _: () = msg_send![self.view, setValue: value forKey: key];
        }
    }

    /// Restrict pointer input to top-down rectangles in the view's CSS pixels.
    /// Painting is unaffected, including for pointer-transparent plugin content.
    pub fn restrict_input(&self, height: f64, rects: &[(f64, f64, f64, f64)]) {
        let flipped: BOOL = unsafe { msg_send![self.view, isFlipped] };
        INPUT_REGIONS.with_borrow_mut(|regions| {
            regions.insert(
                self.view as usize,
                rects.iter().map(|&(x, top, width, h)| {
                    let y = if flipped == YES { top } else { height - top - h };
                    NSRect::new(NSPoint::new(x, y), NSSize::new(width, h))
                }).collect(),
            );
        });
        if rects.is_empty() && !self.full_screen() {
            self.leave_keyboard();
        }
    }

    /// Whether what the person types goes to the page.
    pub fn has_keyboard(&self) -> bool {
        unsafe {
            let window: id = msg_send![self.view, window];
            // A hidden page is in none.
            if window == nil {
                return false;
            }
            let focused: id = msg_send![window, firstResponder];
            focused != nil && focused == self.view
        }
    }

    /// Give the keyboard back to the window, if the page has it.
    pub fn leave_keyboard(&self) {
        unsafe {
            let window: id = msg_send![self.view, window];
            let parent: id = msg_send![self.view, superview];
            if window == nil || parent == nil {
                return;
            }
            let focused: id = msg_send![window, firstResponder];
            if focused == self.view {
                let _: BOOL = msg_send![window, makeFirstResponder: parent];
            }
        }
    }

    /// Leave the wheel to the window in `passed`, top-down rectangles in CSS
    /// pixels, except over the areas `kept`, where the page scrolls across or down.
    pub fn pass_wheel(&self, height: f64, passed: &[(f64, f64, f64, f64)], kept: &[((f64, f64, f64, f64), bool, bool)]) {
        let flipped: BOOL = unsafe { msg_send![self.view, isFlipped] };
        let rect = |&(x, top, width, h): &(f64, f64, f64, f64)| {
            let y = if flipped == YES { top } else { height - top - h };
            NSRect::new(NSPoint::new(x, y), NSSize::new(width, h))
        };
        WHEEL_REGIONS.with_borrow_mut(|regions| {
            let regions = regions.entry(self.view as usize).or_default();
            regions.passed = passed.iter().map(rect).collect();
            regions.kept = kept.iter().map(|(area, across, down)| (rect(area), *across, *down)).collect();
        });
    }

    /// Whether any of the window the page is in can be seen. WebKit slows down
    /// or stops a page that cannot.
    pub fn on_screen(&self) -> bool {
        unsafe {
            let window: id = msg_send![self.view, window];
            // NSWindowOcclusionStateVisible
            window != nil && { let state: usize = msg_send![window, occlusionState]; state & 2 != 0 }
        }
    }

    /// Whether WebKit shows an element of the page on the whole screen, in a
    /// window of its own.
    fn full_screen(&self) -> bool {
        self.view != nil && full_screen::holds(unsafe { &*self.view })
    }

    pub fn hide(&mut self) {
        if self.full_screen() {
            unsafe { full_screen::leave(self.view) };
        }
        if let Some(desk) = unsafe { delegate_ref(&*self.delegate) }.and_then(|state| state.desk.as_ref()) {
            desk.dismiss();
        }
        HOLES.with_borrow_mut(|holes| holes.remove(&(self.view as usize)));
        WHEEL_REGIONS.with_borrow_mut(|regions| regions.remove(&(self.view as usize)));
        INPUT_REGIONS.with_borrow_mut(|regions| regions.remove(&(self.view as usize)));
        POINTER_CAPTURE.with_borrow_mut(|capture| capture.remove(&(self.view as usize)));
        if self.visible {
            unsafe {
                let window: id = msg_send![self.view, window];
                let parent: id = msg_send![self.view, superview];
                let _: () = msg_send![self.view, setHidden: YES];
                let _: BOOL = msg_send![window, makeFirstResponder: parent];
                let _: () = msg_send![self.view, removeFromSuperview];
            }
            self.visible = false;
        }
    }

    /// Drop the web view of a hidden tab. Its configuration and delegate are
    /// retained, so `ensure` can recreate the view when the tab is shown.
    pub fn free(&mut self) {
        if self.view == nil {
            return;
        }
        self.hide();
        unsafe {
            if self.is_guest() {
                observe(self.view, self.delegate, false);
            }
            let _: () = msg_send![self.view, setNavigationDelegate: nil];
            let _: () = msg_send![self.view, setUIDelegate: nil];
            let _: () = msg_send![self.view, stopLoading];
            let _: () = msg_send![self.view, release];
        }
        self.view = nil;
        self.scheme.show(nil);
        self.mask_key.clear();
        self.corners = None;
    }

    fn is_guest(&self) -> bool {
        unsafe { delegate_ref(&*self.delegate) }.is_some_and(|state| state.policy == NavigationPolicy::Guest)
    }

    /// Whether the page is still on its way.
    pub fn is_loading(&self) -> bool {
        let loading: BOOL = unsafe { msg_send![self.view, isLoading] };
        loading == YES
    }

    /// Recreate the web view after `free`; returns whether that happened.
    pub fn ensure(&mut self) -> bool {
        if self.view != nil {
            return false;
        }
        unsafe {
            let frame = NSRect::new(NSPoint::new(0., 0.), NSSize::new(0., 0.));
            let class = if self.has_desk() { shell::view_class() } else { web_view_class() };
            let view: id = msg_send![class, alloc];
            let view: id = msg_send![view, initWithFrame: frame configuration: *self.configuration];
            let _: () = msg_send![view, setNavigationDelegate: self.delegate];
            let _: () = msg_send![view, setUIDelegate: self.delegate];
            if self.is_guest() {
                observe(view, self.delegate, true);
            }
            let _: () = msg_send![view, setHidden: YES];
            self.view = view;
            self.scheme.show(view);
        }
        true
    }

    /// A view that shows local files inside `root`. Scripts in the page run
    /// only with `scripts`; requests to the app's `host` are blocked and the
    /// view keeps no data. Its owner passes [`Event::PolicyInstalled`] to
    /// [`Self::install_policy`] before the file shows.
    pub fn local_file(
        host: Url,
        root: &str,
        scripts: bool,
        events: async_channel::Sender<Event>,
        cx: &mut App,
    ) -> Self {
        let mut page = Self::with_policy(
            host,
            "local-file",
            events,
            cx,
            NavigationPolicy::LocalFile,
            None,
            None,
            false,
        );
        // The constructor's view was made before these preferences; the
        // next `ensure` makes one that has them.
        page.free();
        unsafe {
            let state = &mut *delegate(&*page.delegate);
            state.file_root = Some(root.to_owned());
            let preferences: id = msg_send![*page.configuration, defaultWebpagePreferences];
            let enabled = if scripts { YES } else { NO };
            let _: () = msg_send![preferences, setAllowsContentJavaScript: enabled];
        }
        page
    }

    /// Show the local file at `path`, which must lie inside the view's folder.
    pub fn load_file(&mut self, path: &str) -> bool {
        match self.policy_ready {
            None => {
                self.pending_file = Some(path.to_owned());
                return true;
            }
            Some(false) => return false,
            Some(true) => {}
        }
        if self.view == nil {
            self.ensure();
        }
        if self.view == nil {
            return false;
        }
        unsafe {
            let state = &*delegate(&*self.delegate);
            let Some(root) = state.file_root.clone() else {
                return false;
            };
            if !std::path::Path::new(path).starts_with(&root) {
                return false;
            }
            let file: id = msg_send![class!(NSURL), fileURLWithPath: ns_string(path)];
            let folder: id = msg_send![class!(NSURL), fileURLWithPath: ns_string(&root) isDirectory: YES];
            let navigation: id = msg_send![self.view, loadFileURL: file allowingReadAccessToURL: folder];
            navigation != nil
        }
    }

    pub fn load(&mut self, url: &str) -> bool {
        match self.policy_ready {
            None => {
                self.pending = Some(url.to_owned());
                return true;
            }
            Some(false) => return false,
            Some(true) => {}
        }
        let Ok(value) = CString::new(url) else {
            return false;
        };
        if self.view == nil {
            self.ensure();
        }
        if self.view == nil {
            return false;
        }
        unsafe {
            let state = &*delegate(&*self.delegate);
            if !allowed(url, &state.host, state.policy) {
                return false;
            }
            let value: id = msg_send![class!(NSString), stringWithUTF8String: value.as_ptr()];
            let url: id = msg_send![class!(NSURL), URLWithString: value];
            let request: id = msg_send![class!(NSMutableURLRequest), requestWithURL: url];
            if let Some(cookie) = self.initial_cookie.take() {
                let value = ns_string(&cookie);
                let key = ns_string("Cookie");
                let _: () = msg_send![request, setValue: value forHTTPHeaderField: key];
            }
            let navigation: id = msg_send![self.view, loadRequest: request];
            navigation != nil
        }
    }

    pub fn install_policy(&mut self, installed: bool) {
        self.policy_ready = Some(installed);
        if installed && let Some(url) = self.pending.take() {
            self.load(&url);
        }
        if installed && let Some(path) = self.pending_file.take() {
            self.load_file(&path);
        }
    }

    pub fn parse_address(
        &self,
        value: &str,
    ) -> Result<BrowserTarget, BrowserAddressFailure> {
        let state = unsafe { &*delegate(&*self.delegate) };
        let target = parse_browser_address(value, Some(state.host.as_str()))?;
        if allowed(&target.url, &state.host, state.policy) {
            Ok(target)
        } else {
            Err(BrowserAddressFailure::ApplicationOrigin)
        }
    }

    /// Run `script` in every page this view loads from now on, before any
    /// script of the page itself.
    pub fn at_start(&self, script: &str) {
        unsafe {
            let script = ns_string(script);
            let user: id = msg_send![class!(WKUserScript), alloc];
            // WKUserScriptInjectionTimeAtDocumentStart
            let user: id = msg_send![user, initWithSource: script injectionTime: 0isize forMainFrameOnly: YES];
            let controller: id = msg_send![*self.configuration, userContentController];
            let _: () = msg_send![controller, addUserScript: user];
            let _: () = msg_send![user, release];
        }
    }

    /// Run `script` in the page's main world. String results arrive as
    /// [`Event::Script`]; every other result and script errors reply `None`.
    pub fn evaluate(&self, script: &str, id: u64) {
        unsafe {
            let events = (*delegate(&*self.delegate)).events.clone();
            let source = CString::new(script).unwrap_or_else(|_| CString::new("null").unwrap());
            let source: id = msg_send![class!(NSString), stringWithUTF8String: source.as_ptr()];
            let completion = ConcreteBlock::new(move |result: id, error: id| {
                let text: BOOL = if result == nil {
                    NO
                } else {
                    msg_send![result, isKindOfClass: class!(NSString)]
                };
                let reply = if error == nil && text == YES { string(result) } else { None };
                let _ = events.try_send(Event::Script { id, reply });
            })
            .copy();
            if self.has_desk() {
                shell::evaluate(self.view, source, &completion);
            } else {
                let _: () = msg_send![self.view, evaluateJavaScript: source completionHandler: &*completion];
            }
        }
    }

    /// Run `command` in the annotator's own content world, which page
    /// scripts cannot reach; the reply arrives as [`Event::Annotate`].
    /// `labels` is a JSON object of the note editor's localized labels
    /// (`placeholder`, `save`, `remove`), read by `Start`.
    pub fn annotate(&self, command: Annotate, labels: &str) {
        unsafe {
            let events = (*delegate(&*self.delegate)).events.clone();
            let source = CString::new(command.script(labels)).unwrap();
            let source: id = msg_send![class!(NSString), stringWithUTF8String: source.as_ptr()];
            let world = *self.annotate_world;
            let completion = ConcreteBlock::new(move |result: id, error: id| {
                // A `null` reply arrives as NSNull, which has no UTF8String.
                let text: BOOL = if result == nil {
                    NO
                } else {
                    msg_send![result, isKindOfClass: class!(NSString)]
                };
                let reply = if error == nil && text == YES { string(result) } else { None };
                let _ = events.try_send(Event::Annotate { command, reply });
            })
            .copy();
            let frame: id = nil;
            let _: () = msg_send![self.view, evaluateJavaScript: source inFrame: frame inContentWorld: world completionHandler: &*completion];
        }
    }

    fn has_desk(&self) -> bool {
        unsafe { delegate_ref(&*self.delegate) }.is_some_and(|state| state.desk.is_some())
    }

    fn page_address(&self) -> Option<String> {
        unsafe { url(msg_send![self.view, URL]) }
    }

    pub fn back(&self) {
        unsafe {
            if let Some(state) = delegate_mut(&*self.delegate)
                && state.missed.shown().is_some()
            {
                // The page before the failed address is still there.
                if self.page_address().is_some() {
                    state.missed.leave();
                    for loading in [true, false] {
                        let _ = state.events.try_send(Event::Changed { loading, error: None });
                    }
                }
                return;
            }
            let _: id = msg_send![self.view, goBack];
        }
    }

    pub fn forward(&mut self) {
        let ahead = unsafe { delegate_ref(&*self.delegate) }.and_then(|state| state.missed.ahead().map(str::to_owned));
        if let Some(address) = ahead {
            self.load(&address);
            return;
        }
        unsafe {
            let _: id = msg_send![self.view, goForward];
        }
    }

    pub fn reload(&mut self) {
        let shown = unsafe { delegate_ref(&*self.delegate) }.and_then(|state| state.missed.shown().map(str::to_owned));
        if let Some(address) = shown {
            self.load(&address);
            return;
        }
        unsafe {
            let _: id = msg_send![self.view, reload];
        }
    }

    pub fn state(
        &self,
        loading: bool,
        error: Option<BrowserLoadError>,
    ) -> BrowserFrameState {
        unsafe {
            let state = &*delegate(&*self.delegate);
            let page = self.page_address();
            let missed = state.missed.shown();
            let mut target = missed.or(page.as_deref()).and_then(|url| {
                allowed(url, &state.host, state.policy)
                    .then(|| parse_browser_address(url, None).ok())
                    .flatten()
            });
            if let Some(target) = &mut target {
                let title = if missed.is_none() { string(msg_send![self.view, title]) } else { None };
                match title.filter(|title| !title.is_empty()) {
                    Some(title) => target.title = title,
                    // While it loads, its host names it.
                    None if !loading => target.title = untitled(&target.url),
                    None => {}
                }
            }
            let back: BOOL = msg_send![self.view, canGoBack];
            let forward: BOOL = msg_send![self.view, canGoForward];
            BrowserFrameState {
                address: if target.is_some() {
                    BrowserAddressState::Observed
                } else {
                    BrowserAddressState::Empty
                },
                target,
                loading,
                can_go_back: if missed.is_some() { page.is_some() } else { back == YES },
                can_go_forward: missed.is_none() && (forward == YES || state.missed.ahead().is_some()),
                error,
                sandbox_enabled: None,
            }
        }
    }
}

impl Drop for WebKit {
    fn drop(&mut self) {
        self.hide();
        unsafe {
            if self.has_script_bridge {
                let controller: id = msg_send![*self.configuration, userContentController];
                let name = ns_string(BRIDGE_CHANNEL);
                let _: () = msg_send![controller, removeScriptMessageHandlerForName: name];
                if self.has_desk() {
                    shell::drags::uninstall(controller);
                }
            }
            self.free();
            let state = delegate(&*self.delegate);
            (*self.delegate).set_ivar::<*mut c_void>("state", std::ptr::null_mut());
            drop(Box::from_raw(state));
            let _: () = msg_send![self.delegate, release];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn covers_make_holes_that_never_overlap() {
        use dsh_ui_prelude::gpui::{point, px, size};
        let rect = |x, y, w, h| Bounds::new(point(px(x), px(y)), size(px(w), px(h)));
        let menu = (rect(10.0, 10.0, 100.0, 80.0), 10.0);
        let bar = (rect(100.0, 20.0, 5.0, 40.0), 2.5);
        let page = rect(0.0, 0.0, 400.0, 400.0);
        assert_eq!(holes(&page, &[bar, menu]), [menu], "what a menu holds lies in its hole");
        let hint = (rect(90.0, 80.0, 60.0, 20.0), 6.0);
        assert_eq!(holes(&page, &[menu, hint]), [(rect(10.0, 10.0, 140.0, 90.0), 0.0)]);
        let apart = (rect(300.0, 10.0, 26.0, 26.0), 13.0);
        assert_eq!(holes(&page, &[menu, apart, bar]), [menu, apart]);
        let narrow = rect(0.0, 0.0, 85.0, 400.0);
        assert_eq!(holes(&narrow, &[menu, hint]), [menu], "a hint beside the page cuts nothing");
    }

    #[test]
    fn bridge_messages_require_the_runtime_main_frame() {
        let host = Url::parse("http://127.0.0.1:39847").unwrap();
        let path = "/gpui/plugin-runtime.html";
        let page = "http://127.0.0.1:39847/gpui/plugin-runtime.html";
        assert!(accepts_bridge_message(page, true, &host, path));
        assert!(!accepts_bridge_message(page, false, &host, path));
        assert!(!accepts_bridge_message("http://127.0.0.1:39847/", true, &host, path));
        assert!(!accepts_bridge_message("http://127.0.0.1:39848/gpui/plugin-runtime.html", true, &host, path));
    }

    fn asking(microphone: bool, owns: Option<fn() -> bool>) -> Delegate {
        Delegate {
            microphone,
            events: async_channel::unbounded().0,
            host: Url::parse("http://127.0.0.1:39847").unwrap(),
            policy: NavigationPolicy::HostLocked,
            navigation: nil,
            missed: Missed::default(),
            bridge: None,
            file_root: None,
            desk: owns.map(|owns| shell::Desk::new(Shell { owns, serves: owns, requests: async_channel::unbounded().0 })),
        }
    }

    const OWN: &str = "http://127.0.0.1:39847";
    const OTHERS: [&str; 5] = ["http://127.0.0.1:39848", "https://127.0.0.1:39847", "https://example.com", "http://localhost:39847", ""];

    #[test]
    fn of_the_hidden_pages_only_the_voice_page_gets_the_microphone() {
        assert_eq!(capture(&asking(true, None), true, 1, OWN), Capture::Grant);
        assert_eq!(capture(&asking(false, None), true, 1, OWN), Capture::Ask);
        assert_eq!(capture(&asking(true, None), false, 1, OWN), Capture::Ask);
        for camera in [0, 2] {
            assert_eq!(capture(&asking(true, None), true, camera, OWN), Capture::Ask);
        }
        for other in OTHERS {
            assert_eq!(capture(&asking(true, None), true, 1, other), Capture::Ask, "{other}");
        }
    }

    #[test]
    fn a_page_gets_the_microphone_only_while_it_owns_the_window() {
        let owner = asking(false, Some(|| true));
        assert_eq!(capture(&owner, true, 1, OWN), Capture::Grant);
        assert_eq!(capture(&owner, false, 1, OWN), Capture::Deny, "a frame inside the page");
        for camera in [0, 2] {
            assert_eq!(capture(&owner, true, camera, OWN), Capture::Deny, "the camera, alone or as well");
        }
        for other in OTHERS {
            assert_eq!(capture(&owner, true, 1, other), Capture::Deny, "{other}");
        }
        assert_eq!(capture(&asking(false, Some(|| false)), true, 1, OWN), Capture::Ask, "behind the native window");
    }

    #[test]
    fn a_local_file_view_stays_inside_its_folder() {
        let root = "/Users/me/game/dist";
        assert!(inside_file_root("file:///Users/me/game/dist/index.html", root));
        assert!(inside_file_root("file:///Users/me/game/dist/a%20b/page.html", root));
        assert!(!inside_file_root("file:///Users/me/game/distant/page.html", root));
        assert!(!inside_file_root("file:///Users/me/game/dist/../secret.html", root));
        assert!(!inside_file_root("https://example.com/", root));
        assert!(!allowed("file:///Users/me/game/dist/index.html", &Url::parse("file:///").unwrap(), NavigationPolicy::LocalFile));
    }

    #[test]
    fn guest_navigation_blocks_host_aliases_and_credentials() {
        let host = Url::parse("http://127.0.0.1:39847").unwrap();
        assert!(!allowed("http://localhost:39847/settings", &host, NavigationPolicy::Guest));
        assert!(!allowed("http://[::1]:39847/", &host, NavigationPolicy::Guest));
        assert!(!allowed("https://user@example.com/", &host, NavigationPolicy::Guest));
        assert!(!allowed("file:///etc/hosts", &host, NavigationPolicy::Guest));
        assert!(allowed("https://example.com/", &host, NavigationPolicy::Guest));
        assert!(allowed("http://localhost:39848/", &host, NavigationPolicy::Guest));
    }

    #[test]
    fn host_locked_navigation_stays_on_exact_origin() {
        let host = Url::parse("http://127.0.0.1:39847").unwrap();
        assert!(allowed("http://127.0.0.1:39847/gpui/plugin-runtime.html", &host, NavigationPolicy::HostLocked));
        assert!(!allowed("http://localhost:39847/gpui/plugin-runtime.html", &host, NavigationPolicy::HostLocked));
        assert!(!allowed("http://127.0.0.1:39848/", &host, NavigationPolicy::HostLocked));
        assert!(!allowed("https://127.0.0.1:39847/", &host, NavigationPolicy::HostLocked));
        assert!(!allowed("https://example.com/", &host, NavigationPolicy::HostLocked));
    }

    #[test]
    fn a_page_frames_sites_and_its_own_content_but_no_files_or_programs() {
        for shown in [
            "about:srcdoc",
            "about:blank",
            "https://example.com/player",
            "http://127.0.0.1:8123/preview",
            "data:text/html,x",
            "blob:http://127.0.0.1:39847/x",
        ] {
            assert!(framed(shown), "{shown}");
        }
        for refused in ["about:srcdoc#x", "file:///etc/hosts", "dsh://open", "javascript:alert(1)", "/relative"] {
            assert!(!framed(refused), "{refused}");
        }
    }
}
