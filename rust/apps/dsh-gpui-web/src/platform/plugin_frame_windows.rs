//! The authenticated Windows plugin carrier runs in a separate browser process.

use gpui::{App, Bounds, Pixels, Window};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{
    cell::RefCell, ffi::OsStr, io::Write, os::windows::ffi::OsStrExt, path::PathBuf, rc::Rc,
};
use url::Url;
use webview2_com::{
    AddScriptToExecuteOnDocumentCreatedCompletedHandler, CapturePreviewCompletedHandler,
    CoTaskMemPWSTR, CreateCoreWebView2ControllerCompletedHandler,
    CreateCoreWebView2EnvironmentCompletedHandler, DownloadStartingEventHandler,
    ExecuteScriptCompletedHandler, Microsoft::Web::WebView2::Win32::*,
    NavigationCompletedEventHandler, NavigationStartingEventHandler,
    NewWindowRequestedEventHandler, PermissionRequestedEventHandler, ProcessFailedEventHandler,
    WebMessageReceivedEventHandler, WebResourceRequestedEventHandler,
};
use windows::{
    Win32::{
        Foundation::{E_FAIL, HWND, RECT},
        Graphics::Gdi::{
            CombineRgn, CreateRectRgn, DeleteObject, HRGN, RGN_DIFF, RGN_OR, SetWindowRgn,
        },
        System::Com::{IStream, STREAM_SEEK_SET, StructuredStorage::CreateStreamOnHGlobal},
        UI::{
            Input::KeyboardAndMouse::{GetFocus, SetFocus},
            WindowsAndMessaging::{
                CreateWindowExW, DestroyWindow, HWND_TOP, IsChild, SW_HIDE, SWP_NOACTIVATE,
                SWP_SHOWWINDOW, SetWindowPos, ShowWindow, WINDOW_EX_STYLE, WS_CHILD,
                WS_CLIPCHILDREN, WS_CLIPSIBLINGS,
            },
        },
    },
    core::{Interface, PCWSTR, PWSTR, w},
};

pub(super) use dsh_client_ui_sidebar_browser::units::u169b::holes::holes;

const MAX_BRIDGE_MESSAGE: usize = 2 * 1024 * 1024;
const BRIDGE: &str = r#"
    window.webkit = { messageHandlers: {
        dshBridge: { postMessage: (value) => window.chrome.webview.postMessage(String(value)) }
    } };
"#;

pub(super) enum Event {
    Crashed,
    Script { id: u64, reply: Option<String> },
}

pub(super) struct PageView(Rc<RefCell<PageState>>);

#[derive(Clone)]
enum PagePolicy {
    Plugin {
        cookie: String,
        bridge: async_channel::Sender<String>,
    },
    Guest {
        address: String,
        report: Rc<dyn Fn(bool)>,
    },
    Preview {
        address: String,
        content: Rc<str>,
        cookie: String,
    },
}

struct PageState {
    origin: Url,
    path: String,
    parent: HWND,
    child: HWND,
    controller: Option<ICoreWebView2Controller>,
    web: Option<ICoreWebView2>,
    visible: Option<RECT>,
    scale: f32,
    script: String,
    start: Option<String>,
    registered: bool,
    clip: Option<Bounds<Pixels>>,
    covers: Vec<Bounds<Pixels>>,
    inputs: Option<Vec<(f64, f64, f64, f64)>>,
    events: async_channel::Sender<Event>,
}

fn wide(value: impl AsRef<OsStr>) -> Vec<u16> {
    value.as_ref().encode_wide().chain([0]).collect()
}

fn denied() -> windows::core::Error {
    windows::core::Error::from(E_FAIL)
}

fn from_web(get: impl FnOnce(*mut PWSTR) -> windows::core::Result<()>) -> Option<String> {
    let mut value = PWSTR::null();
    get(&mut value).ok()?;
    Some(CoTaskMemPWSTR::from(value).to_string())
}

fn accepts(origin: &Url, value: &str) -> bool {
    Url::parse(value).is_ok_and(|url| {
        url.origin() == origin.origin() && url.username().is_empty() && url.password().is_none()
    })
}

fn accepts_guest(origin: &Url, value: &str) -> bool {
    use dsh_client_ui_sidebar_browser::units::u169b::parse_browser_address;

    parse_browser_address(value, Some(origin.as_str())).is_ok()
        && Url::parse(value).is_ok_and(|url| {
            url.port_or_known_default() != origin.port_or_known_default()
                || (url.host_str() != origin.host_str()
                    && !matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]")))
        })
}

fn hwnd(window: &Window) -> Option<HWND> {
    match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(HWND(handle.hwnd.get() as _)),
        _ => None,
    }
}

fn install_cookie(
    web: &ICoreWebView2,
    origin: &Url,
    pair: &str,
    path: &str,
) -> windows::core::Result<()> {
    let (name, secret) = pair.split_once('=').ok_or_else(denied)?;
    let host = origin.host_str().ok_or_else(denied)?;
    let domain = wide(host);
    let name = wide(name);
    let value = wide(secret);
    let path = wide(path);
    unsafe {
        let manager = web.cast::<ICoreWebView2_2>()?.CookieManager()?;
        let cookie = manager.CreateCookie(
            PCWSTR(name.as_ptr()),
            PCWSTR(value.as_ptr()),
            PCWSTR(domain.as_ptr()),
            PCWSTR(path.as_ptr()),
        )?;
        cookie.SetIsHttpOnly(true)?;
        cookie.SetSameSite(COREWEBVIEW2_COOKIE_SAME_SITE_KIND_STRICT)?;
        manager.AddOrUpdateCookie(&cookie)
    }
}

fn restrict_cookie_origin(web: &ICoreWebView2, origin: &Url) -> windows::core::Result<()> {
    unsafe {
        // Cookies are host-scoped, so a different loopback port must not
        // receive this controller's private cookie with a subresource request.
        let resource_origin = origin.clone();
        let environment = web.cast::<ICoreWebView2_2>()?.Environment()?;
        web.cast::<ICoreWebView2_22>()?
            .AddWebResourceRequestedFilterWithRequestSourceKinds(
                w!("*"),
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
                COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL,
            )?;
        web.add_WebResourceRequested(
            &WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
                if let Some(args) = args {
                    let request = args.Request()?;
                    if let Some(uri) = from_web(|value| request.Uri(value))
                        && Url::parse(&uri).is_ok_and(|url| {
                            url.host_str() == resource_origin.host_str()
                                && !accepts(&resource_origin, &uri)
                        })
                    {
                        let response = environment.CreateWebResourceResponse(
                            None::<&IStream>,
                            403,
                            w!("Forbidden"),
                            PCWSTR::null(),
                        )?;
                        args.SetResponse(&response)?;
                    }
                }
                Ok(())
            })),
            &mut 0,
        )
    }
}

fn install_handlers(
    web: &ICoreWebView2,
    origin: &Url,
    path: &str,
    bridge: async_channel::Sender<String>,
    events: async_channel::Sender<Event>,
) -> windows::core::Result<()> {
    restrict_cookie_origin(web, origin)?;
    unsafe {
        let settings = web.Settings()?;
        settings.SetAreHostObjectsAllowed(false)?;
        settings.SetAreDefaultScriptDialogsEnabled(false)?;
        settings.SetAreDefaultContextMenusEnabled(false)?;
        settings.SetAreDevToolsEnabled(false)?;
        let mut token = 0;
        let top_origin = origin.clone();
        web.add_NavigationStarting(
            &NavigationStartingEventHandler::create(Box::new(move |_, args| {
                if let Some(args) = args {
                    let accepted = from_web(|value| args.Uri(value))
                        .is_some_and(|value| accepts(&top_origin, &value));
                    args.SetCancel(!accepted)?;
                }
                Ok(())
            })),
            &mut token,
        )?;
        let frame_origin = origin.clone();
        web.add_FrameNavigationStarting(
            &NavigationStartingEventHandler::create(Box::new(move |_, args| {
                if let Some(args) = args {
                    let accepted = from_web(|value| args.Uri(value)).is_some_and(|value| {
                        value == "about:blank" || accepts(&frame_origin, &value)
                    });
                    args.SetCancel(!accepted)?;
                }
                Ok(())
            })),
            &mut token,
        )?;
        web.add_NavigationCompleted(
            &NavigationCompletedEventHandler::create(Box::new(move |_, args| {
                if let Some(args) = args {
                    let mut status = 0;
                    if let Ok(args) = args.cast::<ICoreWebView2NavigationCompletedEventArgs2>() {
                        args.HttpStatusCode(&mut status)?;
                    }
                    let mut success = windows::core::BOOL(0);
                    args.IsSuccess(&mut success)?;
                    if success.as_bool() && status < 400 {
                        log::info!("WebView2 plugin document returned HTTP {status}");
                    } else {
                        let mut error = COREWEBVIEW2_WEB_ERROR_STATUS(0);
                        args.WebErrorStatus(&mut error)?;
                        log::warn!(
                            "WebView2 plugin navigation failed (HTTP {status}, status {})",
                            error.0
                        );
                    }
                }
                Ok(())
            })),
            &mut token,
        )?;
        let message_origin = origin.clone();
        let message_path = path.to_owned();
        web.add_WebMessageReceived(
            &WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
                if let Some(args) = args
                    && let Some(source) = from_web(|value| args.Source(value))
                    && accepts(&message_origin, &source)
                    && Url::parse(&source).is_ok_and(|url| url.path() == message_path)
                    && let Some(message) = from_web(|value| args.TryGetWebMessageAsString(value))
                    && message.len() <= MAX_BRIDGE_MESSAGE
                {
                    let _ = bridge.try_send(message);
                }
                Ok(())
            })),
            &mut token,
        )?;
        web.add_NewWindowRequested(
            &NewWindowRequestedEventHandler::create(Box::new(|_, args| {
                if let Some(args) = args {
                    args.SetHandled(true)?;
                }
                Ok(())
            })),
            &mut token,
        )?;
        web.add_PermissionRequested(
            &PermissionRequestedEventHandler::create(Box::new(|_, args| {
                if let Some(args) = args {
                    args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY)?;
                }
                Ok(())
            })),
            &mut token,
        )?;
        web.add_ProcessFailed(
            &ProcessFailedEventHandler::create(Box::new(move |_, _| {
                let _ = events.try_send(Event::Crashed);
                Ok(())
            })),
            &mut token,
        )
    }
}

fn install_guest_handlers(
    web: &ICoreWebView2,
    origin: &Url,
    report: Rc<dyn Fn(bool)>,
    preview: Option<(&str, Rc<str>)>,
) -> windows::core::Result<()> {
    unsafe {
        let settings = web.Settings()?;
        settings.SetAreHostObjectsAllowed(false)?;
        settings.SetIsWebMessageEnabled(false)?;
        settings.SetAreDevToolsEnabled(false)?;
        settings.SetAreDefaultContextMenusEnabled(false)?;
        settings.SetAreDefaultScriptDialogsEnabled(false)?;
        let mut token = 0;
        let origin = origin.clone();
        let preview_address = preview.as_ref().map(|(address, _)| (*address).to_owned());
        let authorize =
            move |_: Option<ICoreWebView2>,
                  args: Option<ICoreWebView2NavigationStartingEventArgs>| {
                if let Some(args) = args {
                    let allowed = from_web(|value| args.Uri(value)).is_some_and(|value| {
                        value == "about:blank"
                            || match &preview_address {
                                Some(address) => value == *address,
                                None => accepts_guest(&origin, &value),
                            }
                    });
                    args.SetCancel(!allowed)?;
                }
                Ok(())
            };
        web.add_NavigationStarting(
            &NavigationStartingEventHandler::create(Box::new(authorize.clone())),
            &mut token,
        )?;
        web.add_FrameNavigationStarting(
            &NavigationStartingEventHandler::create(Box::new(authorize)),
            &mut token,
        )?;
        let content = RefCell::new(preview.map(|(address, content)| (address.to_owned(), content)));
        web.add_NavigationCompleted(
            &NavigationCompletedEventHandler::create(Box::new(move |web, args| {
                if let Some(args) = args {
                    let mut ok = windows::core::BOOL(0);
                    args.IsSuccess(&mut ok)?;
                    report(ok.as_bool());
                    if ok.as_bool()
                        && let Some(web) = web
                    {
                        let source = from_web(|value| web.Source(value));
                        let trusted = content
                            .borrow()
                            .as_ref()
                            .is_some_and(|(address, _)| source.as_ref() == Some(address));
                        if trusted && let Some((_, content)) = content.borrow_mut().take() {
                            let payload = serde_json::to_string(&*content).map_err(|_| denied())?;
                            let script = wide(format!("window.postMessage({payload}, '*')"));
                            web.ExecuteScript(
                                PCWSTR(script.as_ptr()),
                                &ExecuteScriptCompletedHandler::create(Box::new(|_, _| Ok(()))),
                            )?;
                        }
                    }
                }
                Ok(())
            })),
            &mut token,
        )?;
        web.add_NewWindowRequested(
            &NewWindowRequestedEventHandler::create(Box::new(|_, args| {
                if let Some(args) = args {
                    args.SetHandled(true)?;
                }
                Ok(())
            })),
            &mut token,
        )?;
        web.add_PermissionRequested(
            &PermissionRequestedEventHandler::create(Box::new(|_, args| {
                if let Some(args) = args {
                    args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY)?;
                }
                Ok(())
            })),
            &mut token,
        )?;
        web.cast::<ICoreWebView2_4>()?.add_DownloadStarting(
            &DownloadStartingEventHandler::create(Box::new(|_, args| {
                if let Some(args) = args {
                    args.SetCancel(true)?;
                }
                Ok(())
            })),
            &mut token,
        )
    }
}

fn start_document(state: &Rc<RefCell<PageState>>) -> windows::core::Result<()> {
    let (web, script, start) = {
        let mut state = state.borrow_mut();
        let (Some(web), Some(start)) = (state.web.clone(), state.start.clone()) else {
            return Ok(());
        };
        if state.registered || !accepts(&state.origin, &start) {
            return Ok(());
        }
        state.registered = true;
        let origin = serde_json::to_string(state.origin.origin().ascii_serialization().as_str())
            .map_err(|_| denied())?;
        let path = serde_json::to_string(&state.path).map_err(|_| denied())?;
        let script = format!(
            "if (location.origin === {origin} && location.pathname === {path}) {{ {BRIDGE} {} }}",
            state.script
        );
        (web, script, start)
    };
    let target = web.clone();
    let events = state.borrow().events.clone();
    unsafe {
        web.AddScriptToExecuteOnDocumentCreated(
            PCWSTR(wide(script).as_ptr()),
            &AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(
                move |status, _| {
                    if let Err(error) =
                        status.and_then(|_| target.Navigate(PCWSTR(wide(&start).as_ptr())))
                    {
                        log::warn!("WebView2 could not open the plugin document: {error}");
                        let _ = events.try_send(Event::Crashed);
                    }
                    Ok(())
                },
            )),
        )
    }
}

impl PageView {
    pub(super) fn host_overlay(
        origin: Url,
        path: &str,
        events: async_channel::Sender<Event>,
        bridge: async_channel::Sender<String>,
        cx: &mut App,
        cookie: &str,
    ) -> windows::core::Result<Self> {
        if !matches!(origin.scheme(), "http" | "https")
            || !matches!(origin.host_str(), Some("127.0.0.1" | "[::1]"))
        {
            return Err(denied());
        }
        let parent = cx
            .active_window()
            .or_else(|| cx.windows().into_iter().next())
            .and_then(|window| {
                window
                    .update(cx, |_, window, _| hwnd(window))
                    .ok()
                    .flatten()
            })
            .ok_or_else(denied)?;
        Self::create(
            parent,
            origin,
            path,
            events,
            PagePolicy::Plugin {
                cookie: cookie.to_owned(),
                bridge,
            },
        )
    }

    pub(super) fn guest(
        window: &Window,
        origin: Url,
        address: String,
        report: Rc<dyn Fn(bool)>,
    ) -> windows::core::Result<Self> {
        if !accepts_guest(&origin, &address) {
            return Err(denied());
        }
        Self::create(
            hwnd(window).ok_or_else(denied)?,
            origin,
            "",
            async_channel::bounded(1).0,
            PagePolicy::Guest { address, report },
        )
    }

    pub(super) fn preview(
        window: &Window,
        origin: Url,
        path: &str,
        content: Rc<str>,
    ) -> windows::core::Result<Self> {
        if !matches!(path, "/preview/html/interactive" | "/preview/html/static") {
            return Err(denied());
        }
        let address = origin.join(path).map_err(|_| denied())?.to_string();
        let cookie = crate::transport::host_cookie()
            .ok_or_else(denied)?
            .to_owned();
        Self::create(
            hwnd(window).ok_or_else(denied)?,
            origin,
            path,
            async_channel::bounded(1).0,
            PagePolicy::Preview {
                address,
                content,
                cookie,
            },
        )
    }

    fn create(
        parent: HWND,
        origin: Url,
        path: &str,
        events: async_channel::Sender<Event>,
        policy: PagePolicy,
    ) -> windows::core::Result<Self> {
        let child = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                w!(""),
                WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
                0,
                0,
                0,
                0,
                Some(parent),
                None,
                None,
                None,
            )?
        };
        let state = Rc::new(RefCell::new(PageState {
            origin,
            path: path.into(),
            parent,
            child,
            controller: None,
            web: None,
            visible: None,
            scale: 1.0,
            script: String::new(),
            start: None,
            registered: false,
            clip: None,
            covers: Vec::new(),
            inputs: None,
            events,
        }));
        let page = Self(state);
        let owner = Rc::downgrade(&page.0);
        let data = std::env::var_os("DSH_DESKTOP_USER_DATA_DIR")
            .map(PathBuf::from)
            .ok_or_else(denied)?
            .join(match &policy {
                PagePolicy::Plugin { .. } => "webview2",
                PagePolicy::Guest { .. } => "webview2-browser",
                PagePolicy::Preview { .. } => "webview2-preview",
            });
        unsafe {
            CreateCoreWebView2EnvironmentWithOptions(
                PCWSTR::null(),
                PCWSTR(wide(data.as_os_str()).as_ptr()),
                None,
                &CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(
                    move |status, environment| {
                        let Some(state) = owner.upgrade() else {
                            return Ok(());
                        };
                        let environment = match status.and_then(|_| environment.ok_or_else(denied))
                        {
                            Ok(environment) => environment,
                            Err(error) => {
                                log::warn!("WebView2 environment: {error}");
                                report_failure(&state, &policy);
                                return Ok(());
                            }
                        };
                        let owner = Rc::downgrade(&state);
                        let policy = policy.clone();
                        environment.CreateCoreWebView2Controller(
                            child,
                            &CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
                                move |status, controller| {
                                    let Some(state) = owner.upgrade() else {
                                        return Ok(());
                                    };
                                    let initialize = || -> windows::core::Result<()> {
                                        status?;
                                        let controller = controller.ok_or_else(denied)?;
                                        let web = controller.CoreWebView2()?;
                                        {
                                            let mut state = state.borrow_mut();
                                            match &policy {
                                                PagePolicy::Plugin { cookie, bridge } => {
                                                    install_cookie(
                                                        &web,
                                                        &state.origin,
                                                        cookie,
                                                        "/",
                                                    )?;
                                                    install_handlers(
                                                        &web,
                                                        &state.origin,
                                                        &state.path,
                                                        bridge.clone(),
                                                        state.events.clone(),
                                                    )?;
                                                    controller
                                                        .cast::<ICoreWebView2Controller2>()?
                                                        .SetDefaultBackgroundColor(
                                                            COREWEBVIEW2_COLOR {
                                                                A: 0,
                                                                R: 0,
                                                                G: 0,
                                                                B: 0,
                                                            },
                                                        )?;
                                                }
                                                PagePolicy::Guest { report, .. } => {
                                                    install_guest_handlers(
                                                        &web,
                                                        &state.origin,
                                                        report.clone(),
                                                        None,
                                                    )?;
                                                }
                                                PagePolicy::Preview {
                                                    address,
                                                    content,
                                                    cookie,
                                                } => {
                                                    install_cookie(
                                                        &web,
                                                        &state.origin,
                                                        cookie,
                                                        &state.path,
                                                    )?;
                                                    restrict_cookie_origin(&web, &state.origin)?;
                                                    install_guest_handlers(
                                                        &web,
                                                        &state.origin,
                                                        Rc::new(|_| {}),
                                                        Some((address, content.clone())),
                                                    )?;
                                                }
                                            }
                                            state.controller = Some(controller);
                                            state.web = Some(web.clone());
                                            state.update_window()?;
                                            state.update_clip();
                                        }
                                        match &policy {
                                            PagePolicy::Plugin { .. } => start_document(&state),
                                            PagePolicy::Guest { address, .. }
                                            | PagePolicy::Preview { address, .. } => {
                                                web.Navigate(PCWSTR(wide(address).as_ptr()))
                                            }
                                        }
                                    };
                                    if let Err(error) = initialize() {
                                        log::warn!("WebView2 controller: {error}");
                                        report_failure(&state, &policy);
                                    }
                                    Ok(())
                                },
                            )),
                        )
                    },
                )),
            )?;
        }
        Ok(page)
    }

    pub(super) fn at_start(&self, script: &str) {
        self.0.borrow_mut().script = script.to_owned();
    }

    pub(super) fn load(&mut self, url: &str) {
        self.0.borrow_mut().start = Some(url.to_owned());
        if let Err(error) = start_document(&self.0) {
            log::warn!("WebView2 navigation: {error}");
            let _ = self.0.borrow().events.try_send(Event::Crashed);
        }
    }

    pub(super) fn evaluate(&self, script: &str, id: u64) {
        let state = self.0.borrow();
        let events = state.events.clone();
        let evaluate = || -> windows::core::Result<()> {
            let web = state.web.as_ref().ok_or_else(denied)?;
            let source = from_web(|value| unsafe { web.Source(value) }).ok_or_else(denied)?;
            if !accepts(&state.origin, &source)
                || !Url::parse(&source).is_ok_and(|source| source.path() == state.path)
            {
                return Err(denied());
            }
            let output = events.clone();
            unsafe {
                web.ExecuteScript(
                    PCWSTR(wide(script).as_ptr()),
                    &ExecuteScriptCompletedHandler::create(Box::new(move |status, reply| {
                        let reply = status
                            .ok()
                            .and_then(|_| serde_json::from_str::<String>(&reply).ok());
                        let _ = output.try_send(Event::Script { id, reply });
                        Ok(())
                    })),
                )
            }
        };
        if evaluate().is_err() {
            let _ = events.try_send(Event::Script { id, reply: None });
        }
    }

    pub(super) fn on_screen(&self) -> bool {
        let state = self.0.borrow();
        state.visible.is_some() && state.controller.is_some()
    }

    pub(super) fn capture(&self, path: PathBuf) {
        if !self.on_screen() {
            return;
        }
        let Some(web) = self.0.borrow().web.clone() else {
            return;
        };
        let capture = || unsafe {
            let stream =
                CreateStreamOnHGlobal(windows::Win32::Foundation::HGLOBAL::default(), true)?;
            let pixels = stream.clone();
            web.CapturePreview(
                COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG,
                &stream,
                &CapturePreviewCompletedHandler::create(Box::new(move |status| {
                    if let Err(error) = status
                        .map_err(std::io::Error::other)
                        .and_then(|_| write_preview(&pixels, &path))
                    {
                        log::warn!("WebView2 inspection capture: {error}");
                    }
                    Ok(())
                })),
            )
        };
        if let Err(error) = capture() {
            log::warn!("WebView2 inspection capture: {error}");
        }
    }

    pub(super) fn focus(&self) {
        if let Some(controller) = self.0.borrow().controller.as_ref() {
            let _ = unsafe { controller.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC) };
        }
    }

    pub(super) fn leave_keyboard(&self) {
        let state = self.0.borrow();
        unsafe {
            let focused = GetFocus();
            if focused == state.child || IsChild(state.child, focused).as_bool() {
                let _ = SetFocus(Some(state.parent));
            }
        }
    }

    pub(super) fn hide(&mut self) {
        if self.0.borrow().visible.is_none() {
            return;
        }
        self.leave_keyboard();
        let mut state = self.0.borrow_mut();
        state.visible = None;
        let _ = state.update_window();
    }

    pub(super) fn present(&mut self, bounds: Bounds<Pixels>, window: &Window) {
        let mut state = self.0.borrow_mut();
        let scale = window.scale_factor();
        let rect = physical(bounds, scale);
        if state.scale == scale && state.visible == Some(rect) {
            return;
        }
        state.scale = scale;
        state.visible = Some(rect);
        let _ = state.update_window();
        state.update_clip();
    }

    pub(super) fn cut_out(&mut self, bounds: Bounds<Pixels>, covers: &[(Bounds<Pixels>, f32)]) {
        let mut state = self.0.borrow_mut();
        if state.clip == Some(bounds)
            && state
                .covers
                .iter()
                .eq(covers.iter().map(|(bounds, _)| bounds))
        {
            return;
        }
        state.clip = Some(bounds);
        state.covers = covers.iter().map(|(bounds, _)| *bounds).collect();
        state.update_clip();
    }

    pub(super) fn accept_input(&self) {
        let mut state = self.0.borrow_mut();
        if state.inputs.is_none() {
            return;
        }
        state.inputs = None;
        state.update_clip();
    }

    pub(super) fn restrict_input(&self, _: f64, areas: &[(f64, f64, f64, f64)]) {
        let mut state = self.0.borrow_mut();
        if state.inputs.as_deref() == Some(areas) {
            return;
        }
        state.inputs = Some(areas.to_vec());
        state.update_clip();
    }

    pub(super) fn pass_wheel(
        &self,
        _: f64,
        _: &[(f64, f64, f64, f64)],
        _: &[((f64, f64, f64, f64), bool, bool)],
    ) {
        // The child HWND receives wheel input only on its current clipped region.
    }
}

fn write_preview(stream: &IStream, path: &std::path::Path) -> std::io::Result<()> {
    unsafe {
        stream
            .Seek(0, STREAM_SEEK_SET, None)
            .map_err(std::io::Error::other)?;
        let mut file = std::fs::File::create(path)?;
        let mut chunk = [0u8; 8192];
        loop {
            let mut bytes = 0;
            stream
                .Read(
                    chunk.as_mut_ptr().cast(),
                    chunk.len() as u32,
                    Some(&mut bytes),
                )
                .ok()
                .map_err(std::io::Error::other)?;
            if bytes == 0 {
                return Ok(());
            }
            file.write_all(&chunk[..bytes as usize])?;
        }
    }
}

fn report_failure(state: &Rc<RefCell<PageState>>, policy: &PagePolicy) {
    match policy {
        PagePolicy::Plugin { .. } => {
            let _ = state.borrow().events.try_send(Event::Crashed);
        }
        PagePolicy::Guest { report, .. } => report(false),
        PagePolicy::Preview { .. } => {}
    }
}

fn physical(bounds: Bounds<Pixels>, scale: f32) -> RECT {
    let axis = |origin: Pixels, size: Pixels| {
        let start = f32::from(origin) * scale;
        let end = start + f32::from(size) * scale;
        (start.floor() as i32, end.ceil() as i32)
    };
    let (left, right) = axis(bounds.origin.x, bounds.size.width);
    let (top, bottom) = axis(bounds.origin.y, bounds.size.height);
    RECT {
        left,
        top,
        right,
        bottom,
    }
}

fn relative(mut bounds: RECT, view: RECT) -> RECT {
    bounds.left -= view.left;
    bounds.top -= view.top;
    bounds.right -= view.left;
    bounds.bottom -= view.top;
    bounds
}

unsafe fn region(bounds: RECT) -> HRGN {
    unsafe { CreateRectRgn(bounds.left, bounds.top, bounds.right, bounds.bottom) }
}

impl PageState {
    fn update_window(&self) -> windows::core::Result<()> {
        let Some(controller) = self.controller.as_ref() else {
            return Ok(());
        };
        let Some(rect) = self.visible else {
            return unsafe {
                let _ = ShowWindow(self.child, SW_HIDE);
                controller.SetIsVisible(false)
            };
        };
        let width = rect.right - rect.left;
        let height = rect.bottom - rect.top;
        unsafe {
            SetWindowPos(
                self.child,
                Some(HWND_TOP),
                rect.left,
                rect.top,
                width,
                height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )?;
            controller.SetBounds(RECT {
                left: 0,
                top: 0,
                right: width,
                bottom: height,
            })?;
            controller.SetIsVisible(width > 0 && height > 0)
        }
    }

    fn update_clip(&self) {
        let Some(view) = self.visible else { return };
        let base = self.clip.map_or(
            RECT {
                left: 0,
                top: 0,
                right: view.right - view.left,
                bottom: view.bottom - view.top,
            },
            |clip| relative(physical(clip, self.scale), view),
        );
        unsafe {
            let clip = region(base);
            if let Some(inputs) = self.inputs.as_ref() {
                let interactive = CreateRectRgn(0, 0, 0, 0);
                for &(left, top, width, height) in inputs {
                    let scale = f64::from(self.scale);
                    let input = CreateRectRgn(
                        (left * scale).floor() as i32,
                        (top * scale).floor() as i32,
                        ((left + width) * scale).ceil() as i32,
                        ((top + height) * scale).ceil() as i32,
                    );
                    CombineRgn(Some(interactive), Some(interactive), Some(input), RGN_OR);
                    let _ = DeleteObject(input.into());
                }
                CombineRgn(
                    Some(clip),
                    Some(clip),
                    Some(interactive),
                    windows::Win32::Graphics::Gdi::RGN_AND,
                );
                let _ = DeleteObject(interactive.into());
            }
            for cover in &self.covers {
                let cover = region(relative(physical(*cover, self.scale), view));
                CombineRgn(Some(clip), Some(clip), Some(cover), RGN_DIFF);
                let _ = DeleteObject(cover.into());
            }
            if SetWindowRgn(self.child, Some(clip), true) == 0 {
                let _ = DeleteObject(clip.into());
            }
        }
    }
}

impl Drop for PageState {
    fn drop(&mut self) {
        unsafe {
            if let Some(controller) = &self.controller {
                let _ = controller.Close();
            }
            let _ = DestroyWindow(self.child);
        }
    }
}
