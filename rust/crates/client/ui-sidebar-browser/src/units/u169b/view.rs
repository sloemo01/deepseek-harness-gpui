//! GPUI browser chrome matching the sidebar Browser body.

use std::process::Command;
#[cfg(target_os = "macos")]
use std::{cell::RefCell, rc::Rc};

use dsh_ui_prelude::gpui::{
    self, App, Context, FocusHandle, KeyDownEvent, MouseButton, Render, SharedString, Window, div,
    prelude::*, px,
};
use dsh_ui_prelude::locale::Catalog;
use dsh_ui_prelude::{ActiveTheme, icon};

use super::controller::BrowserController;
use super::frame::BrowserAddressState;
use super::locales;

fn locale(cx: &App) -> dsh_ui_prelude::Locale {
    cx.try_global::<Catalog>()
        .map_or(dsh_ui_prelude::Locale::En, |catalog| catalog.locale())
}

fn text(cx: &App, key: &str) -> SharedString {
    locales::copy(locale(cx), key, &[]).into()
}

fn text_with(cx: &App, key: &str, args: &[(&str, &str)]) -> SharedString {
    locales::copy(locale(cx), key, args).into()
}

/// Interactive native browser chrome. The carrier itself is supplied by the
/// browser-engine seam; this entity owns the same toolbar, restore, validation,
/// sandbox toggle, external-open and status presentation as the oracle.
pub struct BrowserTabView {
    pub controller: BrowserController,
    draft: String,
    draft_revision: u64,
    focus: FocusHandle,
    select_all: bool,
    #[cfg(target_os = "macos")]
    native: Option<NativeTab>,
}

#[cfg(target_os = "macos")]
struct NativeTab {
    carrier: Rc<RefCell<super::webkit::WebKit>>,
    state: super::frame::BrowserFrameState,
    failure: Option<super::model::BrowserAddressFailure>,
    visible: bool,
}

impl BrowserTabView {
    pub fn new(controller: BrowserController, cx: &mut Context<Self>) -> Self {
        let revision = controller.state().address_revision;
        let draft = controller
            .state()
            .frame
            .target
            .as_ref()
            .or(controller.state().restore_target.as_ref())
            .map_or("", |target| target.url.as_str())
            .to_owned();
        Self {
            controller,
            draft,
            draft_revision: revision,
            focus: cx.focus_handle().tab_stop(true),
            select_all: false,
            #[cfg(target_os = "macos")]
            native: None,
        }
    }

    #[cfg(target_os = "macos")]
    pub fn attach_webkit(
        &mut self,
        host: url::Url,
        workspace: &str,
        open_popup: impl Fn(String, &mut App) + 'static,
        cx: &mut Context<Self>,
    ) {
        let (sender, receiver) = async_channel::unbounded();
        self.native = Some(NativeTab {
            carrier: Rc::new(RefCell::new(super::webkit::WebKit::new(
                host, workspace, sender, cx,
            ))),
            state: super::frame::empty_browser_frame(),
            failure: None,
            visible: true,
        });
        cx.spawn(async move |view, cx| {
            while let Ok(event) = receiver.recv().await {
                match event {
                    super::webkit::Event::PolicyInstalled(installed) => {
                        if view
                            .update(cx, |this, cx| {
                                if let Some(native) = &mut this.native {
                                    native.carrier.borrow_mut().install_policy(installed);
                                    if !installed {
                                        native.state.error =
                                            Some(super::frame::BrowserLoadError::default());
                                        native.state.loading = false;
                                        cx.notify();
                                    }
                                }
                            })
                            .is_err()
                        {
                            break;
                        }
                    }
                    super::webkit::Event::Script { .. } | super::webkit::Event::Moved => {}
                    super::webkit::Event::Crashed => {
                        if view
                            .update(cx, |this, cx| {
                                if let Some(native) = &mut this.native {
                                    native.state.error = Some(Default::default());
                                    native.state.loading = false;
                                    cx.notify();
                                }
                            })
                            .is_err()
                        {
                            break;
                        }
                    }
                    // This view offers no annotator.
                    super::webkit::Event::Annotate { .. } => {}
                    super::webkit::Event::Popup(url) => {
                        if cx.update(|cx| open_popup(url, cx)).is_err() {
                            break;
                        }
                    }
                    super::webkit::Event::Changed { loading, error } => {
                        if view
                            .update(cx, |this, cx| {
                                let Some(native) = &mut this.native else {
                                    return;
                                };
                                let mut state = native.carrier.borrow().state(loading, error);
                                if state.target.is_none() {
                                    state.target = native.state.target.clone();
                                }
                                if let Some(target) = &state.target {
                                    if native.state.target.as_ref().map(|old| &old.url)
                                        != Some(&target.url)
                                    {
                                        this.draft = target.url.clone();
                                        this.select_all = false;
                                    }
                                    if !state.loading && state.error.is_none() {
                                        this.controller.observe_native_target(target.clone());
                                    }
                                }
                                native.state = state;
                                cx.notify();
                            })
                            .is_err()
                        {
                            break;
                        }
                    }
                }
            }
        })
        .detach();
    }

    #[cfg(target_os = "macos")]
    pub fn set_webkit_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        if let Some(native) = &mut self.native
            && native.visible != visible
        {
            native.visible = visible;
            if !visible {
                native.carrier.borrow_mut().hide();
            }
            cx.notify();
        }
    }

    #[cfg(target_os = "macos")]
    pub fn load_webkit_url(&mut self, value: &str, cx: &mut Context<Self>) {
        let Some(native) = &mut self.native else {
            return;
        };
        let mut carrier = native.carrier.borrow_mut();
        match carrier.parse_address(value) {
            Ok(target) => {
                let started = carrier.load(&target.url);
                self.draft = target.url.clone();
                native.failure = None;
                native.state.target = Some(target);
                native.state.loading = started;
                native.state.error = (!started).then(super::frame::BrowserLoadError::default);
            }
            Err(reason) => native.failure = Some(reason),
        }
        cx.notify();
    }

    fn sync_draft(&mut self) {
        let state = self.controller.state();
        if self.draft_revision != state.address_revision {
            self.draft_revision = state.address_revision;
            self.draft = state
                .frame
                .target
                .as_ref()
                .or(state.restore_target.as_ref())
                .map_or_else(String::new, |target| target.url.clone());
        }
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        let value = self.draft.clone();
        self.select_all = false;
        #[cfg(target_os = "macos")]
        if self.native.is_some() {
            self.load_webkit_url(&value, cx);
            return;
        }
        self.controller.load_url(&value);
        self.sync_draft();
        cx.notify();
    }

    fn key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let modifiers = &event.keystroke.modifiers;
        if key == "enter" {
            self.submit(cx);
        } else if key == "escape" {
            self.draft = self
                .state()
                .frame
                .target
                .map_or_else(String::new, |target| target.url);
            self.select_all = false;
            cx.notify();
        } else if key == "a" && (modifiers.platform || modifiers.control) {
            self.select_all = true;
            cx.notify();
        } else if key == "backspace" && !modifiers.platform && !modifiers.control {
            if std::mem::take(&mut self.select_all) {
                self.draft.clear();
            } else {
                self.draft.pop();
            }
            cx.notify();
        } else if key == "v" && (modifiers.platform || modifiers.control) {
            if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                if std::mem::take(&mut self.select_all) {
                    self.draft.clear();
                }
                self.draft.push_str(&text.replace(['\r', '\n'], ""));
                cx.notify();
            }
        } else if modifiers.platform || modifiers.control || modifiers.alt {
            return;
        } else if let Some(ch) = &event.keystroke.key_char {
            if std::mem::take(&mut self.select_all) {
                self.draft.clear();
            }
            self.draft.push_str(ch);
            cx.notify();
        } else {
            return;
        }
        cx.stop_propagation();
    }

    fn state(&self) -> super::controller::BrowserControllerState {
        let state = self.controller.state();
        #[cfg(target_os = "macos")]
        if let Some(native) = &self.native {
            return super::controller::BrowserControllerState {
                frame: native.state.clone(),
                address_failure: native.failure,
                restore_target: state
                    .restore_target
                    .filter(|_| native.state.target.is_none()),
                ..state
            };
        }
        state
    }

    fn back(&mut self) {
        #[cfg(target_os = "macos")]
        if let Some(native) = &self.native {
            native.carrier.borrow().back();
            return;
        }
        self.controller.go_back();
    }

    fn forward(&mut self) {
        #[cfg(target_os = "macos")]
        if let Some(native) = &self.native {
            native.carrier.borrow_mut().forward();
            return;
        }
        self.controller.go_forward();
    }

    fn reload(&mut self, cx: &mut Context<Self>) {
        #[cfg(target_os = "macos")]
        if let Some(native) = &self.native {
            if let Some(target) = self
                .state()
                .restore_target
                .or_else(|| native.state.error.as_ref().and(native.state.target.clone()))
            {
                self.load_webkit_url(&target.url, cx);
            } else {
                native.carrier.borrow_mut().reload();
            }
            return;
        }
        let _ = cx;
        self.controller.reload();
    }

    fn tool_button(
        id: &'static str,
        glyph: &'static str,
        enabled: bool,
        cx: &App,
    ) -> gpui::Stateful<gpui::Div> {
        let p = cx.theme().palette;
        div()
            .id(id)
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(28.0))
            .rounded(px(6.0))
            .text_color(if enabled {
                p.alias_label_secondary
            } else {
                p.alias_label_tertiary
            })
            .when(enabled, |element| {
                element
                    .cursor_pointer()
                    .hover(move |style| style.bg(p.alias_interactive_bg_hover))
            })
            .child(icon(glyph).size(16.0))
    }

    fn open_external(url: &str) {
        #[cfg(target_os = "macos")]
        let result = Command::new("open").arg(url).spawn();
        #[cfg(target_os = "windows")]
        let result = Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", url])
            .spawn();
        #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
        let result = Command::new("xdg-open").arg(url).spawn();
        if let Err(error) = result {
            eprintln!("sidebar browser: external open failed: {error}");
        }
    }
}

impl Render for BrowserTabView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_draft();
        let state = self.state();
        let frame = state.frame.clone();
        let target = frame.target.clone().or(state.restore_target.clone());
        let unknown = frame.address == BrowserAddressState::Unknown;
        let external_url = if unknown {
            None
        } else {
            target.as_ref().map(|target| target.url.clone())
        };
        let p = cx.theme().palette;
        let language = locale(cx);
        let mut toolbar = div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .h(px(40.0))
            .px(px(8.0))
            .border_b(px(0.5))
            .border_color(p.alias_border_l2)
            .bg(p.alias_bg_layer_1);

        let back = Self::tool_button(
            "browser-back",
            "chevron-left-outline",
            frame.can_go_back,
            cx,
        )
        .on_click(cx.listener(|this, _, _, cx| {
            this.back();
            cx.notify();
        }));
        let forward = Self::tool_button(
            "browser-forward",
            "chevron-right-outline",
            frame.can_go_forward,
            cx,
        )
        .on_click(cx.listener(|this, _, _, cx| {
            this.forward();
            cx.notify();
        }));
        let reload_enabled = target.is_some();
        let reload = Self::tool_button("browser-reload", "refresh-outline", reload_enabled, cx)
            .on_click(cx.listener(|this, _, _, cx| {
                this.reload(cx);
                cx.notify();
            }));
        toolbar = toolbar.child(back).child(forward).child(reload);

        let draft = if self.draft.is_empty() {
            text(cx, "address.placeholder")
        } else {
            self.draft.clone().into()
        };
        let address = div()
            .id("browser-address")
            .track_focus(&self.focus)
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .h(px(28.0))
            .px(px(9.0))
            .rounded(px(6.0))
            .border(px(0.5))
            .border_color(if state.address_failure.is_some() {
                p.alias_state_error_primary
            } else {
                p.alias_border_l3
            })
            .bg(p.alias_bg_layer_2)
            .when(self.select_all, |element| {
                element.bg(p.alias_state_business_tertiary)
            })
            .text_color(if self.draft.is_empty() {
                p.alias_label_tertiary
            } else {
                p.alias_label_primary
            })
            .text_size(px(13.0))
            .cursor_text()
            .overflow_hidden()
            .whitespace_nowrap()
            .on_key_down(cx.listener(Self::key_down))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, _| {
                    this.focus.focus(window);
                }),
            )
            .child(draft)
            .when(unknown, |element| {
                element.child(
                    div()
                        .ml(px(6.0))
                        .flex_none()
                        .text_color(p.alias_state_warn_primary)
                        .child(text(cx, "address.changed")),
                )
            });
        toolbar = toolbar.child(address);
        toolbar = toolbar.child(
            Self::tool_button("browser-go", "link-outline", true, cx)
                .on_click(cx.listener(|this, _, _, cx| this.submit(cx))),
        );
        toolbar = toolbar.child(
            Self::tool_button(
                "browser-external",
                "right-up-outline",
                external_url.is_some(),
                cx,
            )
            .on_click(cx.listener(move |_, _, _, _| {
                if let Some(url) = &external_url {
                    Self::open_external(url);
                }
            })),
        );
        if let Some(sandboxed) = frame.sandbox_enabled {
            toolbar = toolbar.child(
                Self::tool_button("browser-sandbox", "shield-outline", true, cx)
                    .when(!sandboxed, |element| {
                        element.text_color(p.alias_state_warn_primary)
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.controller.set_sandbox(!sandboxed);
                        cx.notify();
                    })),
            );
        }

        let viewport = div()
            .id("browser-native-viewport")
            .size_full()
            .bg(p.alias_bg_layer_1);
        #[cfg(target_os = "macos")]
        let viewport = if let Some(native) = &self.native
            && native.visible
            && frame.target.is_some()
            && frame.error.is_none()
        {
            let carrier = native.carrier.clone();
            viewport.child(
                gpui::canvas(
                    |_, _, _| (),
                    move |bounds, (), window, _| {
                        let bounds = bounds.intersect(&window.content_mask().bounds);
                        carrier.borrow_mut().present(bounds, window);
                    },
                )
                .size_full(),
            )
        } else {
            if let Some(native) = &self.native {
                native.carrier.borrow_mut().hide();
            }
            viewport
        };
        let mut content = div()
            .relative()
            .flex_1()
            .min_h_0()
            .bg(p.alias_bg_base)
            .child(
                viewport.child(
                    div()
                        .flex()
                        .size_full()
                        .items_center()
                        .justify_center()
                        .text_color(p.alias_label_secondary)
                        .child(if frame.loading {
                            text(cx, "loading")
                        } else {
                            "".into()
                        }),
                ),
            );
        if let Some(restore) = state.restore_target.clone() {
            content = content.child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(8.0))
                            .max_w(px(420.0))
                            .p(px(20.0))
                            .rounded(px(12.0))
                            .bg(p.alias_bg_layer_1)
                            .border(px(0.5))
                            .border_color(p.alias_border_l2)
                            .child(
                                div()
                                    .text_color(p.alias_label_secondary)
                                    .text_size(px(12.0))
                                    .child(text(cx, "restore.previous")),
                            )
                            .child(
                                div()
                                    .text_color(p.alias_label_primary)
                                    .text_size(px(15.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .child(restore.title),
                            )
                            .child(
                                div()
                                    .text_color(p.alias_label_tertiary)
                                    .text_size(px(12.0))
                                    .child(restore.url),
                            )
                            .child(
                                div()
                                    .id("browser-restore")
                                    .px(px(12.0))
                                    .h(px(28.0))
                                    .flex()
                                    .items_center()
                                    .rounded(px(6.0))
                                    .cursor_pointer()
                                    .bg(p.alias_state_business_primary)
                                    .text_color(p.alias_label_on_color)
                                    .hover(move |style| style.bg(p.alias_button_primary_hover))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.reload(cx);
                                        cx.notify();
                                    }))
                                    .child(text(cx, "restore.action")),
                            ),
                    ),
            );
        } else if target.is_none() {
            content = content.child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(p.alias_label_secondary)
                    .text_size(px(14.0))
                    .child(text(cx, "start")),
            );
        }

        let mut root = div()
            .flex()
            .flex_col()
            .size_full()
            .bg(p.alias_bg_base)
            .font_family(cx.theme().typography.text_family.clone())
            .text_color(p.alias_label_primary)
            .child(toolbar);
        if frame.sandbox_enabled == Some(false) {
            root = root.child(
                div()
                    .px(px(12.0))
                    .py(px(6.0))
                    .bg(p.alias_state_warn_tertiary)
                    .text_color(p.alias_state_warn_primary)
                    .text_size(px(12.0))
                    .child(text(cx, "sandbox.warning")),
            );
        }
        if let Some(error) = &frame.error {
            let detail = match (error.code, error.description.as_deref()) {
                (Some(code), Some(description)) => text_with(
                    cx,
                    "load.failed.detail",
                    &[("code", &code.to_string()), ("description", description)],
                ),
                _ => text(cx, "load.failed"),
            };
            root = root.child(
                div()
                    .px(px(12.0))
                    .py(px(6.0))
                    .text_color(p.alias_state_error_primary)
                    .text_size(px(12.0))
                    .child(detail),
            );
        }
        if let Some(failure) = state.address_failure {
            root = root.child(
                div()
                    .px(px(12.0))
                    .py(px(6.0))
                    .text_color(p.alias_state_error_primary)
                    .text_size(px(12.0))
                    .child(text(cx, failure.locale_key())),
            );
        }
        root = root.child(content);
        if unknown {
            root = root.child(
                div()
                    .px(px(12.0))
                    .py(px(5.0))
                    .border_t(px(0.5))
                    .border_color(p.alias_border_l2)
                    .text_color(p.alias_label_tertiary)
                    .text_size(px(12.0))
                    .child(text(cx, "address.unknown")),
            );
        }
        let _ = language;
        root
    }
}
