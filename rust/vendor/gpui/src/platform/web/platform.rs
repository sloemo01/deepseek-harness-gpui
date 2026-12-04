use super::{WebDispatcher, WebDisplay, WebTextSystem, WebWindow};
use crate::{
    Action, AnyWindowHandle, BackgroundExecutor, ClipboardItem, CursorStyle, DummyKeyboardMapper,
    ForegroundExecutor, Keymap, Menu, MenuItem, PathPromptOptions, Platform, PlatformDisplay,
    PlatformKeyboardLayout, PlatformKeyboardMapper, PlatformTextSystem, PlatformWindow,
    SharedString, Task, WindowAppearance, WindowParams,
};
use anyhow::{Result, anyhow};
use futures::channel::oneshot;
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
};

/// Embedding options for the web backend. Set them before
/// [`crate::Application::new`].
#[derive(Clone, Debug, Default)]
pub struct WebLaunchOptions {
    /// Id of the `<canvas>` that hosts the window. When the id is unset or no
    /// element has it, the backend appends a full-viewport canvas to `<body>`.
    pub canvas_id: Option<String>,
    /// Family for `.SystemUIFont` and for families no registered font
    /// provides. Defaults to `Inter`.
    pub default_font_family: Option<String>,
}

pub(crate) type LaunchOptionsSnapshot = WebLaunchOptions;

thread_local! {
    static LAUNCH_OPTIONS: RefCell<WebLaunchOptions> = RefCell::new(WebLaunchOptions::default());
    static CLIPBOARD: RefCell<Option<ClipboardItem>> = const { RefCell::new(None) };
    static CURRENT_CANVAS: RefCell<Option<web_sys::HtmlCanvasElement>> = const { RefCell::new(None) };
}

/// Configures the web backend. Must be called before `Application::new`.
pub fn set_launch_options(options: WebLaunchOptions) {
    LAUNCH_OPTIONS.set(options);
}

pub(crate) fn set_clipboard_item(item: Option<ClipboardItem>) {
    CLIPBOARD.set(item);
}

pub(crate) fn set_current_canvas(canvas: Option<web_sys::HtmlCanvasElement>) {
    CURRENT_CANVAS.set(canvas);
}

/// Whether the browser runs on macOS, where Command is the shortcut modifier.
pub(crate) fn is_mac() -> bool {
    web_sys::window()
        .and_then(|window| window.navigator().user_agent().ok())
        .is_some_and(|agent| agent.contains("Macintosh"))
}

pub(crate) fn dark_mode_query() -> Option<web_sys::MediaQueryList> {
    web_sys::window()?
        .match_media("(prefers-color-scheme: dark)")
        .ok()
        .flatten()
}

pub(crate) fn current_appearance() -> WindowAppearance {
    if dark_mode_query().is_some_and(|query| query.matches()) {
        WindowAppearance::Dark
    } else {
        WindowAppearance::Light
    }
}

fn cursor_css(style: CursorStyle) -> &'static str {
    match style {
        CursorStyle::Arrow => "default",
        CursorStyle::IBeam => "text",
        CursorStyle::Crosshair => "crosshair",
        CursorStyle::ClosedHand => "grabbing",
        CursorStyle::OpenHand => "grab",
        CursorStyle::PointingHand => "pointer",
        CursorStyle::ResizeLeft => "w-resize",
        CursorStyle::ResizeRight => "e-resize",
        CursorStyle::ResizeLeftRight => "ew-resize",
        CursorStyle::ResizeUp => "n-resize",
        CursorStyle::ResizeDown => "s-resize",
        CursorStyle::ResizeUpDown => "ns-resize",
        CursorStyle::ResizeUpLeftDownRight => "nwse-resize",
        CursorStyle::ResizeUpRightDownLeft => "nesw-resize",
        CursorStyle::ResizeColumn => "col-resize",
        CursorStyle::ResizeRow => "row-resize",
        CursorStyle::IBeamCursorForVerticalLayout => "vertical-text",
        CursorStyle::OperationNotAllowed => "not-allowed",
        CursorStyle::DragLink => "alias",
        CursorStyle::DragCopy => "copy",
        CursorStyle::ZoomIn => "zoom-in",
        CursorStyle::ContextualMenu => "context-menu",
        CursorStyle::None => "none",
    }
}

struct WebKeyboardLayout;

impl PlatformKeyboardLayout for WebKeyboardLayout {
    fn id(&self) -> &str {
        "web"
    }

    fn name(&self) -> &str {
        "web"
    }
}

/// gpui platform for the browser main thread.
pub(crate) struct WebPlatform {
    background_executor: BackgroundExecutor,
    foreground_executor: ForegroundExecutor,
    text_system: Arc<WebTextSystem>,
    display: Rc<WebDisplay>,
    active_window: RefCell<Option<AnyWindowHandle>>,
    quit_callbacks: RefCell<Vec<Box<dyn FnMut()>>>,
}

impl WebPlatform {
    pub(crate) fn new() -> Self {
        let dispatcher = Arc::new(WebDispatcher::new());
        let text_system = Arc::new(WebTextSystem::new());
        if let Some(family) = LAUNCH_OPTIONS.with_borrow(|options| options.default_font_family.clone())
        {
            text_system.set_default_family(SharedString::from(family));
        }
        Self {
            background_executor: BackgroundExecutor::new(dispatcher.clone()),
            foreground_executor: ForegroundExecutor::new(dispatcher),
            text_system,
            display: Rc::new(WebDisplay::new()),
            active_window: RefCell::new(None),
            quit_callbacks: RefCell::new(Vec::new()),
        }
    }
}

impl Platform for WebPlatform {
    fn background_executor(&self) -> BackgroundExecutor {
        self.background_executor.clone()
    }

    fn foreground_executor(&self) -> ForegroundExecutor {
        self.foreground_executor.clone()
    }

    fn text_system(&self) -> Arc<dyn PlatformTextSystem> {
        self.text_system.clone()
    }

    fn run(&self, on_finish_launching: Box<dyn 'static + FnOnce()>) {
        // The browser owns the event loop; launching returns to it.
        on_finish_launching();
    }

    fn quit(&self) {
        for callback in self.quit_callbacks.borrow_mut().iter_mut() {
            callback();
        }
    }

    fn restart(&self, _binary_path: Option<PathBuf>) {
        if let Some(window) = web_sys::window() {
            window.location().reload().ok();
        }
    }

    fn activate(&self, _ignoring_other_apps: bool) {}

    fn hide(&self) {}

    fn hide_other_apps(&self) {}

    fn unhide_other_apps(&self) {}

    fn displays(&self) -> Vec<Rc<dyn PlatformDisplay>> {
        vec![self.display.clone()]
    }

    fn primary_display(&self) -> Option<Rc<dyn PlatformDisplay>> {
        Some(self.display.clone())
    }

    fn active_window(&self) -> Option<AnyWindowHandle> {
        *self.active_window.borrow()
    }

    fn open_window(
        &self,
        handle: AnyWindowHandle,
        params: WindowParams,
    ) -> Result<Box<dyn PlatformWindow>> {
        let options = LAUNCH_OPTIONS.with_borrow(Clone::clone);
        let window = WebWindow::new(handle, params, self.display.clone(), options)?;
        *self.active_window.borrow_mut() = Some(handle);
        Ok(Box::new(window))
    }

    fn window_appearance(&self) -> WindowAppearance {
        current_appearance()
    }

    fn open_url(&self, url: &str) {
        if let Some(window) = web_sys::window() {
            window.open_with_url_and_target(url, "_blank").ok();
        }
    }

    fn on_open_urls(&self, _callback: Box<dyn FnMut(Vec<String>)>) {}

    fn register_url_scheme(&self, _url: &str) -> Task<Result<()>> {
        Task::ready(Err(anyhow!("URL schemes cannot be registered from a web page")))
    }

    fn prompt_for_paths(
        &self,
        _options: PathPromptOptions,
    ) -> oneshot::Receiver<Result<Option<Vec<PathBuf>>>> {
        let (sender, receiver) = oneshot::channel();
        sender
            .send(Err(anyhow!("the browser has no host file system paths")))
            .ok();
        receiver
    }

    fn prompt_for_new_path(
        &self,
        _directory: &Path,
        _suggested_name: Option<&str>,
    ) -> oneshot::Receiver<Result<Option<PathBuf>>> {
        let (sender, receiver) = oneshot::channel();
        sender
            .send(Err(anyhow!("the browser has no host file system paths")))
            .ok();
        receiver
    }

    fn can_select_mixed_files_and_dirs(&self) -> bool {
        false
    }

    fn reveal_path(&self, _path: &Path) {}

    fn open_with_system(&self, _path: &Path) {}

    fn on_quit(&self, callback: Box<dyn FnMut()>) {
        self.quit_callbacks.borrow_mut().push(callback);
    }

    fn on_reopen(&self, _callback: Box<dyn FnMut()>) {}

    fn set_menus(&self, _menus: Vec<Menu>, _keymap: &Keymap) {}

    fn set_dock_menu(&self, _menu: Vec<MenuItem>, _keymap: &Keymap) {}

    fn on_app_menu_action(&self, _callback: Box<dyn FnMut(&dyn Action)>) {}

    fn on_will_open_app_menu(&self, _callback: Box<dyn FnMut()>) {}

    fn on_validate_app_menu_command(&self, _callback: Box<dyn FnMut(&dyn Action) -> bool>) {}

    fn app_path(&self) -> Result<PathBuf> {
        Err(anyhow!("a web page has no application path"))
    }

    fn path_for_auxiliary_executable(&self, _name: &str) -> Result<PathBuf> {
        Err(anyhow!("a web page cannot run auxiliary executables"))
    }

    fn set_cursor_style(&self, style: CursorStyle) {
        CURRENT_CANVAS.with_borrow(|canvas| {
            if let Some(canvas) = canvas {
                canvas.style().set_property("cursor", cursor_css(style)).ok();
            }
        });
    }

    fn should_auto_hide_scrollbars(&self) -> bool {
        false
    }

    fn write_to_clipboard(&self, item: ClipboardItem) {
        if let Some(text) = item.text()
            && let Some(window) = web_sys::window()
        {
            // Fire and forget: the promise rejects without a user gesture,
            // and the in-page copy below still serves in-app pastes.
            let _ = window.navigator().clipboard().write_text(&text);
        }
        set_clipboard_item(Some(item));
    }

    fn read_from_clipboard(&self) -> Option<ClipboardItem> {
        CLIPBOARD.with_borrow(Clone::clone)
    }

    fn write_credentials(&self, _url: &str, _username: &str, _password: &[u8]) -> Task<Result<()>> {
        Task::ready(Err(anyhow!("the web backend does not store credentials")))
    }

    fn read_credentials(&self, _url: &str) -> Task<Result<Option<(String, Vec<u8>)>>> {
        Task::ready(Ok(None))
    }

    fn delete_credentials(&self, _url: &str) -> Task<Result<()>> {
        Task::ready(Ok(()))
    }

    fn keyboard_layout(&self) -> Box<dyn PlatformKeyboardLayout> {
        Box::new(WebKeyboardLayout)
    }

    fn keyboard_mapper(&self) -> Rc<dyn PlatformKeyboardMapper> {
        Rc::new(DummyKeyboardMapper)
    }

    fn on_keyboard_layout_change(&self, _callback: Box<dyn FnMut()>) {}
}
